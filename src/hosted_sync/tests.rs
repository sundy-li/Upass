use super::*;
use crate::model::{Entry, Kind};

#[test]
fn bearer_credentials_only_go_to_an_explicit_https_slot() {
    let id = "b".repeat(32);
    let path = format!("/v1/vaults/{id}");
    for bad in [
        format!("http://localhost{path}"),
        format!("https://user@host{path}"),
        format!("https://host{path}?key=x"),
        format!("https://host{path}#token"),
        "https://host/v1/vaults/../".into(),
    ] {
        assert!(Remote::new(bad, "a".repeat(64)).is_err());
    }
    assert!(revision(Some("W/\"3\"")).is_err());
}

#[test]
#[ignore = "run just sync-e2e (temporary TLS server and CA)"]
fn two_devices_over_https() {
    let endpoint = std::env::var("UPASS_TEST_URL").unwrap();
    let mut remote =
        Remote::new(endpoint.clone(), std::env::var("UPASS_TEST_TOKEN").unwrap()).unwrap();
    let pem = std::fs::read(std::env::var_os("UPASS_TEST_CA").unwrap()).unwrap();
    let cert = ureq::tls::Certificate::from_pem(&pem).unwrap();
    remote.agent = Remote::agent(
        ureq::tls::TlsConfig::builder()
            .root_certs([cert].into())
            .build(),
    );
    let write = |s: &mut Session, head: Head| {
        let Step::Push(rev, bytes) = s.reconcile(&endpoint, head).unwrap() else {
            panic!("expected push")
        };
        let h = remote.push(rev, bytes).unwrap();
        s.remember(&endpoint, &h).unwrap();
        h
    };
    let a = tempfile::tempdir().unwrap();
    let b = tempfile::tempdir().unwrap();
    let pass = "temporary sync test password";
    let mut alice = Session::create(a.path(), pass).unwrap();
    let mut entry = Entry::blank(Kind::Login);
    let id = entry.id;
    entry.title = "fixture login".into();
    entry.secret = "never-on-server-fixture".into();
    alice.transact(|r| r.put(entry)).unwrap();
    let first = write(&mut alice, remote.get().unwrap());
    let mut bob = Session::restore_bytes(b.path(), first.bytes.clone(), pass).unwrap();
    bob.remember(&endpoint, &first).unwrap();
    alice
        .transact(|r| {
            r.entries[0].secret = "alpha".into();
            Ok(())
        })
        .unwrap();
    bob.transact(|r| {
        r.entries[0].secret = "beta".into();
        let mut e = Entry::blank(Kind::Note);
        e.title = "offline note".into();
        r.put(e)
    })
    .unwrap();
    let Step::Push(stale, bytes) = bob.reconcile(&endpoint, remote.get().unwrap()).unwrap() else {
        panic!()
    };
    write(&mut alice, remote.get().unwrap());
    assert!(remote.push(stale, bytes).is_err());
    let Step::Merge(plan) = bob.reconcile(&endpoint, remote.get().unwrap()).unwrap() else {
        panic!("expected merge")
    };
    assert!(plan.descriptions(true)[0].contains("password"));
    assert!(plan.descriptions(false)[0].contains("密码"));
    assert!(bob.apply_merge(&endpoint, &plan, &[]).is_err());
    bob.apply_merge(&endpoint, &plan, &[true]).unwrap();
    assert_eq!(bob.data.get(id).unwrap().secret, "alpha");
    assert_eq!(bob.data.entries.len(), 2);
    assert!(b.path().join("before-hosted-sync.upass").is_file());
    write(&mut bob, remote.get().unwrap());
    assert!(matches!(
        alice.reconcile(&endpoint, remote.get().unwrap()).unwrap(),
        Step::Done(_)
    ));
    assert_eq!(alice.data.entries.len(), 2);
    assert!(alice.reconcile(&endpoint, first).is_err()); // rollback
    let mut corrupt = remote.get().unwrap();
    corrupt.rev += 1;
    corrupt.bytes[51] ^= 1;
    assert!(alice.reconcile(&endpoint, corrupt).is_err());
    alice
        .rekey(pass, "new test password", "new test password")
        .unwrap();
    assert!(alice.reconcile(&endpoint, remote.get().unwrap()).is_err());
    drop(bob);
    assert_eq!(
        Session::unlock(b.path(), pass).unwrap().data.entries.len(),
        2
    );
}
