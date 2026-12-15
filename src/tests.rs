use crate::{model::*, vault::*};
use std::fs;
#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;
use tempfile::tempdir;
#[test]
fn tag_catalog_is_backward_compatible_and_counts_only_live_distinct_entries() {
    let mut records: Records = serde_json::from_str(r#"{"entries":[]}"#).unwrap();
    records.create_tag(" Work ").unwrap();
    records.create_tag("Empty").unwrap();
    assert!(records.create_tag("work").is_err());
    assert!(records.create_tag("a，b").is_err());
    let mut e = sample();
    e.tags = "work， Work , Workshop, 个人".into();
    records.put(e).unwrap();
    let mut trash = sample();
    trash.tags = "WORK, hidden".into();
    trash.trashed = true;
    records.put(trash).unwrap();
    let restored: Records = serde_json::from_slice(&serde_json::to_vec(&records).unwrap()).unwrap();
    assert_eq!(
        restored.tag_counts(),
        [
            ("Empty".into(), 0),
            ("Work".into(), 1),
            ("Workshop".into(), 1),
            ("个人".into(), 1)
        ]
    );
    assert_eq!(join_tags("A， b, a,  "), "A, b");
}
const PASS: &str = "Example-only master phrase!";
fn sample() -> Entry {
    let mut e = Entry::blank(Kind::Login);
    e.title = "测试账号 – café".into();
    e.secret = "Example-secret-731!".into();
    e.account = "qa@example.test".into();
    e.tags = "sample, 演示".into();
    e
}
#[test]
fn archive_roundtrips_without_affecting_active_tag_or_risk_counts() {
    let mut r = Records::default();
    let mut a = sample();
    let b = sample();
    assert!(serde_json::to_value(&a).unwrap().get("archived").is_none());
    a.archived = true;
    let id = a.id;
    r.put(a).unwrap();
    r.put(b).unwrap();
    let r: Records = serde_json::from_slice(&serde_json::to_vec(&r).unwrap()).unwrap();
    assert!(r.get(id).unwrap().archived);
    assert!(r.risk_ids().is_empty());
    assert!(r.tag_counts().iter().all(|(_, count)| *count == 1));
}
#[test]
fn moving_login_to_note_keeps_private_values_and_otp() {
    let mut e = sample();
    let source = e.clone();
    e.extra = "https://example.test".into();
    e.otp = "JBSWY3DPEHPK3PXP".into();
    e.recategorize(Kind::Note);
    assert!(e.secret.is_empty() && e.account.is_empty() && e.extra.is_empty());
    assert_eq!(e.custom.len(), 3);
    assert!(
        e.custom
            .iter()
            .any(|f| f.name == "密码" && f.value == source.secret)
    );
    assert_eq!(e.otp, "JBSWY3DPEHPK3PXP");
    assert_eq!(e.tags, source.tags);
    e.validate().unwrap();
}
#[test]
fn create_save_reopen_encrypts_every_field() {
    let dir = tempdir().unwrap();
    let p = dir.path();
    let mut s = Session::create(p, PASS).unwrap();
    let e = sample();
    let id = e.id;
    s.transact(|r| r.put(e)).unwrap();
    let bytes = fs::read(p.join("personal.upass")).unwrap();
    for value in [
        PASS,
        "测试账号",
        "Example-secret-731!",
        "qa@example.test",
        "演示",
    ] {
        assert!(!bytes.windows(value.len()).any(|w| w == value.as_bytes()));
    }
    #[cfg(unix)]
    assert_eq!(
        fs::metadata(p.join("personal.upass"))
            .unwrap()
            .permissions()
            .mode()
            & 0o777,
        0o600
    );
    assert!(Session::unlock(p, PASS).is_err());
    drop(s);
    assert!(Session::unlock(p, "bad").is_err());
    let opened = Session::unlock(p, PASS).unwrap();
    assert_eq!(opened.data.get(id).unwrap().title, "测试账号 – café");
}
#[test]
fn refuses_new_overwrite_and_conflicting_edits() {
    let d = tempdir().unwrap();
    let p = d.path();
    drop(Session::create(p, PASS).unwrap());
    assert!(Session::create(p, "another safe phrase").is_err());
    let mut s = Session::unlock(p, PASS).unwrap();
    let path = p.join("personal.upass");
    let mut changed = fs::read(&path).unwrap();
    let last = changed.len() - 1;
    changed[last] ^= 1;
    fs::write(&path, &changed).unwrap();
    assert!(s.transact(|r| r.put(sample())).is_err());
    assert!(s.data.entries.is_empty());
    assert_eq!(fs::read(&path).unwrap(), changed);
    drop(s);
    assert!(Session::unlock(p, PASS).is_err());
}
#[test]
fn backups_rekey_restore_and_reject_corruption() {
    let d = tempdir().unwrap();
    let new = tempdir().unwrap();
    let p = d.path();
    let mut s = Session::create(p, PASS).unwrap();
    s.transact(|r| r.put(sample())).unwrap();
    let backup = p.join("snapshot.upass");
    s.backup(&backup).unwrap();
    assert!(s.backup(&backup).is_err());
    assert!(
        s.rekey("wrong", "new test long phrase", "new test long phrase")
            .is_err()
    );
    s.rekey(PASS, "new test long phrase", "new test long phrase")
        .unwrap();
    drop(s);
    assert!(Session::unlock(p, PASS).is_err());
    assert_eq!(
        Session::unlock(p, "new test long phrase")
            .unwrap()
            .data
            .entries
            .len(),
        1
    );
    assert!(Session::restore(new.path(), &backup, "wrong").is_err());
    assert!(!exists(new.path()));
    assert_eq!(
        Session::restore(new.path(), &backup, PASS)
            .unwrap()
            .data
            .entries
            .len(),
        1
    );
    assert!(Session::restore(new.path(), &backup, PASS).is_err());
}
#[test]
fn invalid_or_truncated_file_is_not_overwritten() {
    let d = tempdir().unwrap();
    let p = d.path().join("personal.upass");
    for v in [b"".as_slice(), b"UPASS\x01\r\n", b"{}"] {
        fs::write(&p, v).unwrap();
        assert!(Session::unlock(d.path(), PASS).is_err());
        assert_eq!(fs::read(&p).unwrap(), v);
    }
}
#[test]
fn rejects_bad_password_and_bad_records() {
    assert!(check_new("short", "short").is_err());
    assert!(check_new(PASS, "not the same").is_err());
    let mut s = Session::demo();
    let count = s.data.entries.len();
    assert!(s.transact(|r| r.put(Entry::blank(Kind::Login))).is_err());
    let mut e = sample();
    e.otp = "bad!".into();
    assert!(s.transact(|r| r.put(e)).is_err());
    assert_eq!(s.data.entries.len(), count);
}
#[test]
fn otp_matches_rfc6238_sha1_truncated_to_six_digits() {
    let seed = "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ";
    assert_eq!(totp(seed, 59).unwrap(), "287082");
    assert_eq!(totp(seed, 1111111109).unwrap(), "081804");
    assert_eq!(totp(seed, 2000000000).unwrap(), "279037");
    assert!(totp("A", 0).is_err());
}
#[test]
fn random_password_policy() {
    for n in [16, 24, 32] {
        let a = generate(n, true);
        assert_eq!(a.len(), n);
        assert!(a.bytes().any(|c| c.is_ascii_uppercase()));
        assert!(a.bytes().any(|c| c.is_ascii_lowercase()));
        assert!(a.bytes().any(|c| c.is_ascii_digit()));
        assert!(a.bytes().any(|c| !c.is_ascii_alphanumeric()));
        assert_ne!(a, generate(n, true));
        assert!(
            generate(n, false)
                .bytes()
                .all(|c| c.is_ascii_alphanumeric())
        );
    }
}
#[test]
fn pinyin_search_matches_bank_initials_and_full_readings() {
    let mut e = Entry::default();
    e.title = "中国建设银行".into();
    for q in [
        "jsyh",
        " JSYH ",
        "jiansheyinhang",
        "yinhang",
        "建设银行",
        "zgjsyh",
    ] {
        assert!(e.matches(q), "{q}");
    }
    assert!(!e.matches("jsyhz"));
    e.title = "重庆123".into();
    e.tags = "支付宝".into();
    e.account = "张三".into();
    e.secret = "建设银行".into();
    e.notes = "工商银行".into();
    for q in ["cq123", "chongqing", "zfb", "zhangsan"] {
        assert!(e.matches(q), "{q}");
    }
    assert!(!e.matches("jsyh"));
    assert!(!e.matches("gsyh"));
}
#[test]
fn search_excludes_secrets_and_risk_excludes_trash() {
    let mut r = Records::default();
    let a = sample();
    assert!(a.matches("CAFÉ"));
    assert!(a.matches("演示"));
    assert!(!a.matches("Example-secret"));
    let mut b = sample();
    let id = b.id;
    r.put(a.clone()).unwrap();
    r.put(b.clone()).unwrap();
    assert_eq!(r.risk(&a), Some("密码重复使用"));
    b.trashed = true;
    r.put(b).unwrap();
    assert_eq!(r.risk(&a), None);
    assert_eq!(r.entries.len(), 2);
    assert!(r.get(id).unwrap().trashed);
}
