use super::*;
use crate::model::{Entry, Kind};
#[test]
fn private_export_requires_fresh_auth_and_produces_portable_encrypted_key() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let master = "fixture master secret";
    let phrase = "export test phrase";
    let mut s = Session::create(dir.path(), master).unwrap();
    let mut entry = Entry::blank(Kind::SshKey);
    entry.title = "export fixture".into();
    let id = entry.id;
    s.transact(|r| r.put(entry)).unwrap();
    s.generate_agent_key(id).unwrap();
    for (m, p, c) in [
        ("", phrase, phrase),
        ("wrong master", phrase, phrase),
        (master, "", ""),
        (master, phrase, "mismatch"),
    ] {
        assert!(s.encrypted_agent_key(id, m, p, c).is_err());
    }
    let pem = s.encrypted_agent_key(id, master, phrase, phrase).unwrap();
    assert!(
        ssh_key::PrivateKey::from_openssh(pem.as_bytes())
            .unwrap()
            .is_encrypted()
    );
    let path = dir.path().join("exported");
    write(&path, pem.as_bytes(), true).unwrap();
    assert!(write(&path, b"replacement", true).is_err());
    assert_eq!(
        std::fs::metadata(&path).unwrap().permissions().mode() & 0o777,
        0o600
    );
    let derived = std::process::Command::new("/usr/bin/ssh-keygen")
        .args(["-y", "-P", phrase, "-f"])
        .arg(&path)
        .output()
        .unwrap();
    assert!(derived.status.success());
    assert_eq!(
        String::from_utf8(derived.stdout).unwrap().trim(),
        crate::key_agent::public(&s.data.get(id).unwrap().agent_key.as_ref().unwrap().public)
    );
    assert!(crate::ssh::private_key::read_seed(&path, "incorrect").is_err());
    assert!(crate::ssh::private_key::read_seed(&path, phrase).is_ok());
    s.transact(|r| {
        r.entries[0].trashed = true;
        Ok(())
    })
    .unwrap();
    assert!(s.encrypted_agent_key(id, master, phrase, phrase).is_err());
}
#[test]
fn signing_touch_requires_current_enrollment_and_correct_vault_key() {
    let dir = tempfile::tempdir().unwrap();
    let s = Session::create(dir.path(), "temporary signing fixture").unwrap();
    let key = &s.disk.as_ref().unwrap().key;
    let blob = b"fixture enrollment";
    assert!(!s.verify_signing_touch(blob, key));
    std::fs::write(dir.path().join("biometric-v1.local"), blob).unwrap();
    assert!(s.verify_signing_touch(blob, key));
    assert!(!s.verify_signing_touch(blob, &Zeroizing::new([0; 32])));
    assert!(!s.verify_signing_touch(b"previous enrollment", key));
}
#[test]
fn agent_key_survives_rekey_and_encrypted_restore_not_exports() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let pass = "synthetic vault password";
    let new = "synthetic new password";
    let mut s = Session::create(&root.join("local"), pass).unwrap();
    let mut e = Entry::blank(Kind::Server);
    e.title = "demo ssh key".into();
    let id = e.id;
    s.transact(|r| r.put(e)).unwrap();
    s.generate_agent_key(id).unwrap();
    assert!(s.generate_agent_key(id).is_err());
    assert!(s.authorize_agent("incorrect").is_err());
    let signature = s.agent_sign(id, b"test fixture").unwrap();
    let json = root.join("portable.json");
    s.export_json(&json).unwrap();
    assert!(!std::fs::read_to_string(json).unwrap().contains("agent_key"));
    let share = root.join("share");
    let sharepass = "synthetic share password";
    s.export_share(id, &share, sharepass, sharepass).unwrap();
    let mut receiver = Session::demo();
    receiver.import_share(&share, sharepass).unwrap();
    assert!(receiver.data.entries.last().unwrap().agent_key.is_none());
    s.rekey(pass, new, new).unwrap();
    let backup = root.join("backup");
    s.backup(&backup).unwrap();
    let mut restored = Session::restore(&root.join("restored"), &backup, new).unwrap();
    assert_eq!(restored.agent_sign(id, b"test fixture").unwrap(), signature);
    restored
        .transact(|r| {
            r.entries[0].archived = true;
            Ok(())
        })
        .unwrap();
    assert!(restored.agent_sign(id, b"test fixture").is_err());
}
