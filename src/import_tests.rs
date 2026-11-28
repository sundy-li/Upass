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
    preview.apply(&mut r, migration::Policy::Merge).unwrap();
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
fn import_resolves_tags_and_handles_title_conflicts_without_losing_secrets() {
    use migration::Policy;
    let mut r = Records::default();
    let mut local = Entry::blank(Kind::Email);
    local.title = "Mail".into();
    let id = local.id;
    local.secret = ["old", "secret"].join(" ");
    local.tags = "local".into();
    local.notes = "local note".into();
    r.put(local).unwrap();
    let bytes=serde_json::to_vec(&json!({"tags":[{"uuid":"a","title":"Work"},{"uuid":"b","name":"Empty"},{"uuid":"c","name":"Personal","items":["mail-id"]}],"folders":[{"uuid":"f","title":"Finance"}],"items":[{"uuid":"mail-id","category":"email","title":" mail ","note":"incoming note","tags":[{"uuid":"a"},"work"],"folders":["f"],"fields":[{"type":"email","value":"test@example.test"},{"type":"password","value":"new secret"}]}]})).unwrap();
    let p = migration::parse(&bytes, &r).unwrap();
    assert_eq!(p.conflicts, 1);
    let mut replaced = r.clone();
    let differences = p.conflicts_for(&r);
    assert_eq!(differences[0].0, id);
    assert!(differences[0].3.contains(&"密码"));
    assert!(!format!("{differences:?}").contains("new secret"));
    p.apply_choices(
        &mut replaced,
        Policy::Separate,
        &[(id, Policy::Replace)].into_iter().collect(),
    )
    .unwrap();
    let x = replaced.get(id).unwrap();
    assert_eq!(x.secret, "new secret");
    assert!(!x.tags.contains("local"));
    assert_eq!(x.notes, "incoming note");
    let mut separate = r.clone();
    p.apply(&mut separate, Policy::Separate).unwrap();
    assert_eq!(separate.entries.len(), 2);
    assert_eq!(separate.get(id).unwrap().secret, "old secret");
    p.apply(&mut r, Policy::Merge).unwrap();
    let x = r.get(id).unwrap();
    assert_eq!(x.secret, "old secret");
    assert_eq!(x.account, "test@example.test");
    assert_eq!(x.tags, "local, Personal, Work, Finance");
    assert!(x.notes.contains("local note") && x.notes.contains("incoming note"));
    assert_eq!(x.custom[0].value, "new secret");
    assert!(r.tag_counts().contains(&("Empty".into(), 0)));
    migration::parse(&bytes, &r)
        .unwrap()
        .apply(&mut r, Policy::Merge)
        .unwrap();
    assert_eq!(r.get(id).unwrap().custom.len(), 1);
    let mut dup = r.get(id).unwrap().clone();
    dup.id = id.wrapping_add(1);
    r.put(dup).unwrap();
    let p = migration::parse(&bytes, &r).unwrap();
    assert_eq!((p.conflicts, p.ambiguous), (0, 1));
    p.apply(&mut r, Policy::Replace).unwrap();
    assert_eq!(r.entries.len(), 3);
    assert_eq!(r.get(id).unwrap().secret, "old secret");
}
#[test]
fn nested_folders_become_path_tags_and_cycles_are_rejected() {
    let folders = json!([{"uuid":"child","title":"Mail","parent_uuid":"root"},{"uuid":"root","title":"Work"}]);
    let data = json!({"folders":folders,"items":[{"title":"Example","folders":["child"],"template_type":"network.wifi"}]});
    let mut r = Records::default();
    migration::parse(&serde_json::to_vec(&data).unwrap(), &r)
        .unwrap()
        .apply(&mut r, migration::Policy::Merge)
        .unwrap();
    assert_eq!(r.entries[0].tags, "Work/Mail");
    assert!(r.entries[0].kind == Kind::Wireless);
    let mut bad = data;
    bad["folders"][1]["parent_uuid"] = json!("child");
    assert!(migration::parse(&serde_json::to_vec(&bad).unwrap(), &r).is_err());
}
#[test]
fn migration_rejects_invalid_batch() {
    for bytes in [
        br#"{"items":[{"title":"valid"},{}]}"#.as_slice(),
        br#"{"not_items":[]}"#,
        br#"{"items":[{"title":"a","folders":["missing-id"]}]}"#,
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
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(d.path(), d.path().join("vaults/link")).unwrap();
        assert!(library::path(d.path(), "link").is_err());
    }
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
