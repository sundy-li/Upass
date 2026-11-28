use super::*;
use serde_json::json;
use std::io::{Cursor, Write};
fn fixture(version: u8, file_bytes: usize) -> Cursor<Vec<u8>> {
    let i = json!({"uuid":"same-id","categoryUuid":"001","state":"archived","overview":{"title":"QA","url":"https://example.test","tags":["Work"]},"details":{"loginFields":[{"designation":"username","value":"qa@example.test"},{"designation":"password","value":"sample-only"}],"passwordHistory":[{"value":"qa-old","time":42}],"sections":[{"title":"Auth","fields":[{"title":"OTP","value":{"totp":"JBSWY3DPEHPK3PXP"}},{"title":"file","value":{"file":{"documentId":"doc","fileName":"test.bin"}}}]}]}});
    let v = |id: &str| json!({"attrs":{"uuid":id,"name":id},"items":[i.clone()]});
    let data =
        json!({"accounts":[{"attrs":{"uuid":"a","accountName":"Demo"},"vaults":[v("A"),v("B")]}]});
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for (name, bytes) in [
        (
            "export.attributes",
            serde_json::to_vec(&json!({"version":version})).unwrap(),
        ),
        ("export.data", serde_json::to_vec(&data).unwrap()),
        ("files/doc___test.bin", vec![1; file_bytes]),
    ] {
        zip.start_file(
            name,
            zip::write::SimpleFileOptions::default()
                .compression_method(zip::CompressionMethod::Deflated),
        )
        .unwrap();
        zip.write_all(&bytes).unwrap();
    }
    zip.finish().unwrap()
}
#[test]
fn selected_vault_migrates_and_restores_secrets_otp_and_attachments() {
    let batch = parse(fixture(3, 30)).unwrap();
    assert_eq!(batch.len(), 2);
    let empty = Records::default();
    assert_eq!(batch[0].counts(&empty), [1, 0, 0, 0]);
    let dir = tempfile::tempdir().unwrap();
    let mut session = crate::vault::Session::create(dir.path(), "demo-only long pass").unwrap();
    session.import_transaction(|r| batch[0].apply(r)).unwrap();
    assert_eq!(batch[0].counts(&session.data), [0, 0, 1, 0]);
    assert_eq!(batch[1].counts(&session.data), [1, 0, 0, 0]);
    let drive = tempfile::tempdir().unwrap();
    session.choose_backup_location(drive.path()).unwrap();
    let backup = std::fs::read_dir(session.backup_location().unwrap())
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    drop(session);
    drop(dir);
    let fresh = tempfile::tempdir().unwrap();
    let restored =
        crate::vault::Session::restore(fresh.path(), &backup, "demo-only long pass").unwrap();
    let e = &restored.data.entries[0];
    assert!(e.archived);
    assert_eq!(e.secret, "sample-only");
    assert_eq!(e.account, "qa@example.test");
    assert_eq!(
        totp(&e.otp, 600).unwrap(),
        totp("JBSWY3DPEHPK3PXP", 600).unwrap()
    );
    assert_eq!(e.history[0].value, "qa-old");
    assert_eq!(e.tags, "Work");
    assert_eq!(
        data_encoding::BASE64
            .decode(e.attachments[0].encoded.as_bytes())
            .unwrap(),
        vec![1; 30]
    );
    let dest = fresh.path().join("export.json");
    restored.export_json(&dest).unwrap();
    assert!(restored.export_json(&dest).is_err());
    let x: Value = serde_json::from_slice(&std::fs::read(dest).unwrap()).unwrap();
    assert_eq!(x["vault"]["entries"][0]["title"], "QA");
}
#[test]
fn oversized_attachment_is_named_in_preview_and_wrong_version_rejected() {
    let b = parse(fixture(3, (1 << 20) + 1)).unwrap();
    assert_eq!(b[0].counts(&Records::default()), [0, 1, 0, 0]);
    assert!(b[0].rows[0].issues.iter().any(|s| s.contains("test.bin")));
    assert!(parse(fixture(42, 0)).is_err());
}
