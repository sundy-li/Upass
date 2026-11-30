use super::*;
const PASS: &str = "test password only";
#[test]
fn authenticated_removal_is_local_scoped_and_requires_exclusivity() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let personal = crate::library::PERSONAL;
    let first = Session::create(root, PASS).unwrap();
    first.rotate_backups().unwrap();
    let other_dir = crate::library::path(root, "Work").unwrap();
    drop(Session::create(&other_dir, PASS).unwrap());
    let external = tempfile::tempdir().unwrap();
    first.choose_backup_location(external.path()).unwrap();
    let outside = first.backup_location().unwrap();
    let verify = |n: &str, p: &str| Removal::verify(root.to_owned(), n.to_owned(), p);
    assert!(verify(personal, PASS).is_err());
    drop(first);
    let base = root.join(format!("hosted-{}.base", "0".repeat(64)));
    for file in [
        base.clone(),
        root.join("sync-pairing-v1.local"),
        root.join("before-import.upass"),
        root.join("preferences.json"),
        root.join("my-export.upass"),
    ] {
        fs::write(file, b"dummy").unwrap();
    }
    assert!(verify(personal, "wrong").is_err());
    assert!(verify("../Work", PASS).is_err());
    assert!(exists(root) && base.exists());
    drop(verify(personal, PASS).unwrap());
    assert!(exists(root)); // abandoned confirmation
    verify(personal, PASS).unwrap().commit().unwrap();
    assert!(
        !exists(root)
            && !base.exists()
            && !root.join("sync-pairing-v1.local").exists()
            && !root.join("before-import.upass").exists()
    );
    assert_eq!(
        fs::read_dir(root.join("automatic-backups"))
            .unwrap()
            .count(),
        0
    );
    assert!(fs::read_dir(outside).unwrap().count() > 0);
    assert!(root.join("preferences.json").exists() && root.join("my-export.upass").exists());
    assert!(Session::unlock(&other_dir, PASS).is_ok());
    verify("Work", PASS).unwrap().commit().unwrap();
    assert!(!exists(&other_dir));
    assert!(!crate::library::names(root).contains(&"Work".to_owned()));
    assert!(Session::create(root, PASS).is_ok());
}
#[cfg(unix)]
#[test]
fn symlink_backup_directory_never_deletes_target() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    drop(Session::create(root, PASS).unwrap());
    let outside = tempfile::tempdir().unwrap();
    let keep = outside.path().join("backup-2026-01-01.upass");
    fs::write(&keep, b"keep").unwrap();
    std::os::unix::fs::symlink(outside.path(), root.join("automatic-backups")).unwrap();
    assert!(
        Removal::verify(root.to_owned(), crate::library::PERSONAL.into(), PASS)
            .unwrap()
            .commit()
            .is_err()
    );
    assert!(keep.exists() && exists(root));
}
