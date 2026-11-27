use crate::{library, migration, model::*, vault::Session};
use data_encoding::BASE32_NOPAD;
use serde_json::json;
use tempfile::tempdir;
#[test]
fn enpass_subset_import_preserves_custom_and_deduplicates() {
    let item = json!({"title":"示例","category":"login","favorite":1,"note":"fixture","tags":["work"],"fields":[{"type":"username","value":"test@example.test"},{"type":"password","value":"dummy-only"},{"type":"url","value":"https://example.test"},{"type":"text","label":"PIN","sensitive":1,"value":"1234"}]});
    let bytes =
        serde_json::to_vec(&json!({"items":[item.clone(),item,{"title":"gone","trashed":true}]}))
            .unwrap();
    let mut r = Records::default();
    let preview = migration::parse(&bytes, &r).unwrap();
    assert_eq!(
        (preview.len(), preview.duplicates, preview.trash),
        (1, 1, 1)
    );
    assert!(r.entries.is_empty());
    preview.apply(&mut r).unwrap();
    let e = &r.entries[0];
    assert!(e.favorite);
    assert_eq!(e.secret, "dummy-only");
    assert_eq!(e.account, "test@example.test");
    assert_eq!(e.custom[0].name, "PIN");
    assert_eq!(e.custom[0].value, "1234");
    assert_eq!(e.tags, "work");
    assert!(!e.matches("1234"));
    assert_eq!(migration::parse(&bytes, &r).unwrap().len(), 0);
}
#[test]
fn migration_rejects_invalid_batch() {
    for bytes in [
        br#"{"items":[{"title":"valid"},{}]}"#.as_slice(),
        br#"{"not_items":[]}"#,
        b"bad",
    ] {
        assert!(migration::parse(bytes, &Records::default()).is_err());
    }
}
#[test]
fn vault_names_confined_and_independent() {
    for bad in ["", "..", "/tmp/vault", "a/b", "a\\b", " white"] {
        assert!(library::validate(bad).is_err());
    }
    let d = tempdir().unwrap();
    let other = library::path(d.path(), "工作").unwrap();
    drop(Session::create(&other, "test-only phrase").unwrap());
    assert_eq!(library::names(d.path()), ["私人保管库", "工作"]);
    assert!(!crate::vault::exists(d.path()));
    std::os::unix::fs::symlink(d.path(), d.path().join("vaults/link")).unwrap();
    assert!(library::path(d.path(), "link").is_err());
}
#[test]
fn uri_otp_vectors_and_parameters() {
    for (algorithm, len, expected) in [
        ("SHA1", 20, "94287082"),
        ("SHA256", 32, "46119246"),
        ("SHA512", 64, "90693936"),
    ] {
        let key: Vec<u8> = b"1234567890".iter().copied().cycle().take(len).collect();
        let uri = format!(
            "otpauth://totp/Fixture?secret={}&issuer=Demo&algorithm={algorithm}&digits=8",
            BASE32_NOPAD.encode(&key)
        );
        assert_eq!(totp(&uri, 59).unwrap(), expected);
    }
    for uri in [
        "otpauth://hotp/x?secret=JBSWY3DPEHPK3PXP",
        "otpauth://totp/x?period=0&secret=JBSWY3DPEHPK3PXP",
        "otpauth://totp/x?algorithm=bad&secret=JBSWY3DPEHPK3PXP",
    ] {
        assert!(totp(uri, 0).is_err());
    }
}
#[test]
fn only_http_sites_can_be_opened() {
    assert_eq!(
        website("example.test").as_deref(),
        Some("https://example.test/")
    );
    for u in [
        "file:///etc/hosts",
        "custom://hello",
        "javascript:alert(1)",
        "https://user:pass@example.test",
        "//example.test",
        "a\nb.test",
    ] {
        assert!(website(u).is_none());
    }
}
