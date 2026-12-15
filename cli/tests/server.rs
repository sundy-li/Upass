use data_encoding::BASE64URL_NOPAD;
use rusqlite::{Connection, params};
use sha2::{Digest, Sha256};
use std::process::Command;
fn admin(dir: &tempfile::TempDir) -> Command {
    let mut c = Command::new(env!("CARGO_BIN_EXE_upass"));
    c.arg("server");
    c.env("UPASS_DB", dir.path().join("sync.db"));
    c
}
#[test]
fn legacy_upgrade() {
    let dir = tempfile::tempdir().unwrap();
    let db = Connection::open(dir.path().join("sync.db")).unwrap();
    db.execute_batch("CREATE TABLE slots(id TEXT PRIMARY KEY,auth BLOB NOT NULL,head INTEGER NOT NULL DEFAULT 0);CREATE TABLE versions(slot TEXT,rev INTEGER,body BLOB NOT NULL,PRIMARY KEY(slot,rev));").unwrap();
    let id = "a".repeat(32);
    let auth = Sha256::digest(b"fixture").to_vec();
    db.execute("INSERT INTO slots VALUES(?,?,1)", params![id, auth])
        .unwrap();
    db.execute(
        "INSERT INTO versions VALUES(?,1,?)",
        params![id, vec![1u8; 60]],
    )
    .unwrap();
    for _ in 0..2 {
        assert!(
            admin(&dir)
                .arg("--service-list")
                .output()
                .unwrap()
                .status
                .success()
        )
    }
    let saved: (Vec<u8>, i64, Vec<u8>) = db
        .query_row(
            "SELECT auth,head,body FROM slots JOIN versions ON id=slot AND head=rev WHERE id=?",
            [id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .unwrap();
    assert_eq!(saved, (auth, 1, vec![1u8; 60]));
}
#[test]
fn revoked_stays_revoked() {
    let dir = tempfile::tempdir().unwrap();
    let id = "a".repeat(64);
    let f = dir.path().join("grant");
    std::fs::write(
        &f,
        serde_json::json!({"version":1,"id":id,"sealed":BASE64URL_NOPAD.encode(&[1;32])})
            .to_string(),
    )
    .unwrap();
    let register = || {
        admin(&dir)
            .arg("--service-grant")
            .arg(&f)
            .output()
            .unwrap()
            .status
            .success()
    };
    assert!(register());
    assert!(
        admin(&dir)
            .args(["--service-revoke", &id])
            .output()
            .unwrap()
            .status
            .success()
    );
    assert!(!register());
}
