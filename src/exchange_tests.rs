use crate::{model::*, vault::Session};
use std::fs;
use tempfile::tempdir;
const PASS: &str = "QA offline vault pass";
fn login() -> Entry {
    let mut e = Entry::blank(Kind::Login);
    e.title = "Same title".into();
    e.account = "demo@example.test".into();
    e.secret = "previous-password".into();
    e
}
#[test]
fn history_is_bounded_and_only_changes_with_password() {
    let mut r = Records::default();
    let mut e = login();
    let id = e.id;
    r.put(e.clone()).unwrap();
    for n in 0..7 {
        e.secret = format!("password number {n}");
        r.put(e.clone()).unwrap();
    }
    let old = r.get(id).unwrap().password_changed;
    e.tags = "new tag".into();
    r.put(e).unwrap();
    let e = r.get(id).unwrap();
    assert_eq!(e.history.len(), 5);
    assert_eq!(e.history[0].value, "password number 5");
    assert_eq!(e.password_changed, old);
}
#[test]
fn audit_filter_handles_overlap_without_treating_empty_as_reused() {
    let mut r = Records::default();
    for s in ["a", "a", "", ""] {
        let mut e = login();
        e.secret = s.into();
        r.put(e).unwrap();
    }
    assert_eq!(r.filtered_risks(1).len(), 2);
    assert_eq!(r.filtered_risks(2).len(), 2);
    assert_eq!(r.filtered_risks(3).len(), 2);
    assert_eq!(r.filtered_risks(0).len(), 4);
}
#[test]
fn tags_rename_merge_delete_including_archived_and_trashed() {
    let mut r = Records::default();
    r.create_tag("Keep").unwrap();
    for i in 0..3 {
        let mut e = login();
        e.tags = "Home,Keep".into();
        e.archived = i == 1;
        e.trashed = i == 2;
        r.put(e).unwrap();
    }
    r.change_tag("HOME", Some("House"), false).unwrap();
    r.change_tag("House", Some("Keep"), true).unwrap();
    assert!(r.entries.iter().all(|e| e.tags == "Keep"));
    r.change_tag("Keep", None, false).unwrap();
    assert_eq!(r.entries.len(), 3);
    assert!(r.entries.iter().all(|e| e.tags.is_empty()));
}
#[test]
fn shares_are_independent_authenticated_and_exclude_history() {
    let dir = tempdir().unwrap();
    let mut s = Session::create(dir.path(), PASS).unwrap();
    let p = dir.path().join("test.upshare");
    let share = "separate QA share pass";
    let mut e = login();
    let id = e.id;
    e.attachments.push(Attachment {
        name: "hello.bin".into(),
        encoded: "AAEC".into(),
    });
    s.transact(|r| r.put(e.clone())).unwrap();
    e.secret = "current-password".into();
    s.transact(|r| r.put(e)).unwrap();
    assert!(s.export_share(id, &p, PASS, PASS).is_err());
    s.export_share(id, &p, share, share).unwrap();
    assert!(s.export_share(id, &p, share, share).is_err());
    let raw = fs::read(&p).unwrap();
    assert!(!raw.windows(4).any(|b| b == b"AAEC"));
    assert!(s.import_share(&p, PASS).is_err());
    s.import_share(&p, share).unwrap();
    let received = &s.data.entries[1];
    assert_ne!(received.id, id);
    assert!(received.history.is_empty());
    assert_eq!(received.attachments[0].encoded, "AAEC");
    assert_eq!(received.secret, s.data.entries[0].secret);
    let mut bad = raw;
    *bad.last_mut().unwrap() ^= 1;
    fs::write(&p, bad).unwrap();
    assert!(s.import_share(&p, share).is_err());
    assert_eq!(s.data.entries.len(), 2);
}
#[test]
fn import_preflight_and_undo_keep_both_full_snapshots() {
    let dir = tempdir().unwrap();
    let mut s = Session::create(dir.path(), PASS).unwrap();
    s.import_transaction(|r| r.put(login())).unwrap();
    let snapshot = fs::read(dir.path().join("before-import.upass")).unwrap();
    assert!(s.import_transaction(|_| Err("cancel")).is_err());
    assert_eq!(
        fs::read(dir.path().join("before-import.upass")).unwrap(),
        snapshot
    );
    s.undo_import().unwrap();
    assert!(s.data.entries.is_empty());
    let other = tempdir().unwrap();
    let saved = Session::restore(
        other.path(),
        &dir.path().join("before-rollback.upass"),
        PASS,
    )
    .unwrap();
    assert_eq!(saved.data.entries.len(), 1);
}
#[test]
fn folder_sync_fast_forward_and_divergence_preserve_both_sides() {
    let a = tempdir().unwrap();
    let b = tempdir().unwrap();
    let cloud = tempdir().unwrap();
    let mut one = Session::create(a.path(), PASS).unwrap();
    one.sync_folder(cloud.path()).unwrap();
    let initial = fs::read_dir(cloud.path().join("Upass-Snapshots"))
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    let mut two = Session::restore(b.path(), &initial, PASS).unwrap();
    two.sync_folder(cloud.path()).unwrap();
    one.transact(|r| r.put(login())).unwrap();
    one.sync_folder(cloud.path()).unwrap();
    two.sync_folder(cloud.path()).unwrap();
    assert_eq!(two.data.entries[0].account, "demo@example.test");
    let mut theirs = login();
    theirs.title = "theirs".into();
    two.transact(|r| r.put(theirs)).unwrap();
    two.sync_folder(cloud.path()).unwrap();
    let mut ours = login();
    ours.title = "ours".into();
    one.transact(|r| r.put(ours)).unwrap();
    assert!(one.sync_folder(cloud.path()).is_err());
    assert_eq!(one.data.entries[1].title, "ours");
    assert_eq!(two.data.entries[1].title, "theirs");
}
#[test]
fn unsafe_attachment_names_and_invalid_payloads_rejected() {
    for bad in ["../oops", "/tmp/oops", "foo:bar", ".", "", "a\nb"] {
        assert!(!crate::transfer::safe_name(bad));
    }
    let mut e = login();
    e.attachments.push(Attachment {
        name: "ok".into(),
        encoded: "%%".into(),
    });
    assert!(e.validate().is_err());
}
