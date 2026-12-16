use data_encoding::HEXLOWER;
use rand::{RngCore, rngs::OsRng};
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    path::Path,
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use subtle::ConstantTimeEq;

pub type Result<T> = std::result::Result<T, Error>;
#[derive(Debug)]
pub enum Error {
    Database,
    Invalid,
    Denied,
    Conflict,
    ReadOnly,
}
impl From<rusqlite::Error> for Error {
    fn from(_: rusqlite::Error) -> Self {
        Self::Database
    }
}
pub fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64
}
pub fn random<const N: usize>() -> String {
    let mut b = [0; N];
    OsRng.fill_bytes(&mut b);
    HEXLOWER.encode(&b)
}
pub fn digest(token: &str) -> [u8; 32] {
    Sha256::digest(token.as_bytes()).into()
}
pub fn hex(s: &str, n: usize) -> bool {
    s.len() == n
        && s.bytes()
            .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
}
pub fn open(path: &Path) -> Result<Connection> {
    let db = Connection::open(path)?;
    db.busy_timeout(Duration::from_secs(10))?;
    Ok(db)
}
pub fn init(path: &Path) -> Result<Connection> {
    let mut db = open(path)?;
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    tx.execute_batch(include_str!("schema.sql"))?;
    tx.commit()?;
    Ok(db)
}
pub fn owner(db: &Connection, id: &str) -> Result<(Vec<u8>, i64)> {
    db.query_row("SELECT auth,head FROM slots WHERE id=?", [id], |r| {
        Ok((r.get(0)?, r.get(1)?))
    })
    .optional()?
    .ok_or(Error::Denied)
}
pub fn provision(db: &mut Connection, existing: Option<&str>) -> Result<(String, String)> {
    let token = random::<32>();
    let auth = digest(&token);
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let id = if let Some(id) = existing {
        if tx.execute("UPDATE slots SET auth=? WHERE id=?", params![auth, id])? != 1 {
            return Err(Error::Denied);
        }
        tx.execute("DELETE FROM invites WHERE slot=?", [id])?;
        id.to_owned()
    } else {
        let id = random::<16>();
        tx.execute("INSERT INTO slots(id,auth) VALUES(?,?)", params![id, auth])?;
        id
    };
    tx.commit()?;
    Ok((id, token))
}
pub fn add(db: &Connection, slot: &str, auth: &[u8], role: &str) -> Result<String> {
    if !matches!(role, "reader" | "editor") || auth.len() != 32 {
        return Err(Error::Invalid);
    }
    let (master, _) = owner(db, slot)?;
    if bool::from(master.ct_eq(auth)) {
        return Err(Error::Invalid);
    }
    let id = random::<16>();
    db.execute(
        "INSERT INTO members(id,slot,auth,role) VALUES(?,?,?,?)",
        params![id, slot, auth, role],
    )?;
    Ok(id)
}
pub fn remove(db: &Connection, slot: Option<&str>, id: &str) -> Result<()> {
    if db.execute(
        "DELETE FROM members WHERE id=?1 AND (?2 IS NULL OR slot=?2)",
        params![id, slot],
    )? != 1
    {
        return Err(Error::Denied);
    }
    db.execute("DELETE FROM device_info WHERE id=?", [id])?;
    db.execute("DELETE FROM device_sync WHERE id=?", [id])?;
    Ok(())
}
pub fn access(db: &Connection, slot: &str, auth: &[u8]) -> Result<(i64, bool, Option<String>)> {
    let (master, head) = owner(db, slot)?;
    if bool::from(master.ct_eq(auth)) {
        return Ok((head, true, None));
    }
    db.query_row(
        "SELECT role,id FROM members WHERE slot=? AND auth=?",
        params![slot, auth],
        |r| Ok((head, r.get::<_, String>(0)? == "editor", Some(r.get(1)?))),
    )
    .optional()?
    .ok_or(Error::Denied)
}
pub fn mark(db: &Connection, id: Option<String>) -> Result<()> {
    if let Some(id) = id {
        db.execute(
            "INSERT OR REPLACE INTO device_sync(id,last_sync) VALUES(?,?)",
            params![id, now()],
        )?;
    }
    Ok(())
}
pub fn publish(
    db: &mut Connection,
    slot: &str,
    auth: &[u8],
    parent: i64,
    body: &[u8],
    items: Option<u32>,
) -> Result<(i64, i64)> {
    if !(52..=16 * 1024 * 1024).contains(&body.len())
        || !(body.starts_with(b"UPASS\x01\r\n")
            || body.starts_with(b"UPASS\x02\r\n")
            || (body.len() >= 112 && body.starts_with(b"UPASS\x03\r\n")))
    {
        return Err(Error::Invalid);
    }
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let (head, write, id) = access(&tx, slot, auth)?;
    if !write {
        return Err(Error::ReadOnly);
    }
    if head != parent {
        return Err(Error::Conflict);
    }
    if head > 0 {
        let salt: Vec<u8> = tx.query_row(
            "SELECT substr(body,9,16) FROM versions WHERE slot=? AND rev=?",
            params![slot, head],
            |r| r.get(0),
        )?;
        if salt != body[8..24] {
            return Err(Error::Conflict);
        }
    }
    let rev = head.checked_add(1).ok_or(Error::Conflict)?;
    tx.execute(
        "INSERT INTO versions(slot,rev,body) VALUES(?,?,?)",
        params![slot, rev, body],
    )?;
    tx.execute("UPDATE slots SET head=? WHERE id=?", params![rev, slot])?;
    let modified = now();
    tx.execute(
        "INSERT OR REPLACE INTO vault_stats(slot,rev,items,modified) VALUES(?,?,?,?)",
        params![slot, rev, items, modified],
    )?;
    tx.execute(
        "DELETE FROM versions WHERE slot=? AND rev<=?",
        params![slot, rev - 16],
    )?;
    mark(&tx, id)?;
    tx.commit()?;
    Ok((rev, modified))
}
#[test]
fn v3_snapshot_boundary() {
    let mut db = init(Path::new(":memory:")).unwrap();
    let (slot, key) = provision(&mut db, None).unwrap();
    let mut body = [0; 112];
    body[..8].copy_from_slice(b"UPASS\x03\r\n");
    assert!(publish(&mut db, &slot, &digest(&key), 0, &body[..111], None).is_err());
    assert!(publish(&mut db, &slot, &digest(&key), 0, &body, Some(0)).is_ok());
}
#[test]
fn snapshot_history_and_permissions() {
    let mut db = init(Path::new(":memory:")).unwrap();
    let (slot, key) = provision(&mut db, None).unwrap();
    let auth = digest(&key);
    let reader = digest("reader");
    let member = add(&db, &slot, &reader, "reader").unwrap();
    let mut body = [0; 60];
    body[..8].copy_from_slice(b"UPASS\x02\r\n");
    assert!(matches!(
        publish(&mut db, &slot, &reader, 0, &body, None),
        Err(Error::ReadOnly)
    ));
    for i in 0..20 {
        assert_eq!(
            publish(&mut db, &slot, &auth, i, &body, Some(3)).unwrap().0,
            i + 1
        )
    }
    assert!(matches!(
        publish(&mut db, &slot, &auth, 0, &body, None),
        Err(Error::Conflict)
    ));
    body[8] = 1;
    assert!(matches!(
        publish(&mut db, &slot, &auth, 20, &body, None),
        Err(Error::Conflict)
    ));
    assert_eq!(
        db.query_row("SELECT count(*) FROM versions", [], |r| r.get::<_, i64>(0))
            .unwrap(),
        16
    );
    remove(&db, None, &member).unwrap();
    assert!(access(&db, &slot, &reader).is_err());
}
pub fn field<'a>(v: &'a Value, k: &str) -> Result<&'a str> {
    v[k].as_str().ok_or(Error::Invalid)
}
pub fn pair(db: &mut Connection, slot: &str, auth: &[u8], op: &str, v: &Value) -> Result<Value> {
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let (master, head) = owner(&tx, slot)?;
    if head == 0 || (op != "claim" && !bool::from(master.ct_eq(auth))) {
        return Err(Error::Denied);
    }
    let time = now();
    tx.execute("DELETE FROM invites WHERE expires<=?", [time])?;
    let out = match op {
        "create" => {
            let role = field(v, "role")?;
            if !matches!(role, "reader" | "editor") {
                return Err(Error::Invalid);
            }
            let invite = random::<32>();
            tx.execute(
                "INSERT OR REPLACE INTO invites(slot,auth,owner,role,expires) VALUES(?,?,?,?,?)",
                params![slot, digest(&invite), master, role, time + 300],
            )?;
            json!({"invite":invite,"expires":time+300})
        }
        "list" => {
            let mut stmt=tx.prepare("SELECT m.id,m.role,d.name,d.added,s.last_sync FROM members m LEFT JOIN device_info d ON d.id=m.id LEFT JOIN device_sync s ON s.id=m.id WHERE m.slot=? ORDER BY d.added DESC,m.id")?;
            let devices=stmt.query_map([slot],|r|Ok(json!({"id":r.get::<_,String>(0)?,"role":r.get::<_,String>(1)?,"device":r.get::<_,Option<String>>(2)?.unwrap_or_else(||"Legacy".into()),"added":r.get::<_,Option<i64>>(3)?,"last_sync":r.get::<_,Option<i64>>(4)?})))?.collect::<rusqlite::Result<Vec<_>>>()?;
            json!({"devices":devices})
        }
        "revoke" => {
            remove(&tx, Some(slot), field(v, "id")?)?;
            json!({})
        }
        "claim" => {
            use rand::Rng;
            let name = field(v, "device")?;
            let hash = field(v, "digest")?;
            if !hex(hash, 64)
                || name.trim().is_empty()
                || name.chars().count() > 48
                || !name
                    .chars()
                    .all(|c| c.is_alphanumeric() || "_ .-".contains(c))
            {
                return Err(Error::Invalid);
            }
            let code = format!("{:06}", OsRng.gen_range(0..1_000_000));
            let member = HEXLOWER
                .decode(hash.as_bytes())
                .map_err(|_| Error::Invalid)?;
            if tx.execute("UPDATE invites SET device=?,member=?,code=? WHERE slot=? AND auth=? AND owner=? AND role=? AND member IS NULL",params![name,member,code,slot,auth,master,field(v,"role")?])?!=1{return Err(Error::Denied)}
            json!({"code":code})
        }
        "approve" | "cancel" => {
            let invite = digest(field(v, "invite")?);
            let result = if op == "approve" {
                let (role,name,key):(String,String,Vec<u8>)=tx.query_row("SELECT role,device,member FROM invites WHERE slot=? AND auth=? AND owner=? AND code=? AND member IS NOT NULL",params![slot,invite,master,field(v,"code")?],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?))).optional()?.ok_or(Error::Denied)?;
                let id = add(&tx, slot, &key, &role)?;
                tx.execute(
                    "INSERT INTO device_info(id,name,added) VALUES(?,?,?)",
                    params![id, name, time],
                )?;
                json!({"id":id})
            } else {
                json!({})
            };
            if tx.execute(
                "DELETE FROM invites WHERE slot=? AND auth=? AND owner=?",
                params![slot, invite, master],
            )? != 1
            {
                return Err(Error::Denied);
            }
            result
        }
        _ => return Err(Error::Denied),
    };
    tx.commit()?;
    Ok(out)
}
