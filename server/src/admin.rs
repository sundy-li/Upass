use super::*;
use axum::{
    Router,
    extract::{Request, State},
    http::StatusCode as S,
    response::{IntoResponse, Response},
};
use rusqlite::OptionalExtension;
use std::{
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use subtle::ConstantTimeEq;
pub const DEFAULT: SocketAddr =
    SocketAddr::new(std::net::IpAddr::V4(std::net::Ipv4Addr::LOCALHOST), 18766);
fn check(addr: SocketAddr) -> io::Result<()> {
    if !addr.ip().is_loopback() || addr.port() == 0 {
        return Err(io::Error::other("Admin requires a loopback address"));
    }
    Ok(())
}
pub fn launch(db: &Connection, addr: SocketAddr, no_open: bool) -> Run {
    check(addr)?;
    if !io::stdout().is_terminal() {
        return Err("Interactive terminal required".into());
    }
    std::net::TcpStream::connect_timeout(&addr, Duration::from_secs(1))?;
    let code = random::<10>();
    if db.execute(
        "UPDATE local_admin SET login_hash=?,expires=? WHERE addr=?",
        params![digest(&code), now() + 120, addr.to_string()],
    )? != 1
    {
        return Err("Check the admin address and UPASS_DB".into());
    }
    let url = format!("http://{addr}/");
    println!("Upass Server · {url}\nOne-time login code (expires in 2 minutes): {code}");
    if !no_open {
        open::that(url)?
    }
    Ok(())
}
struct Admin {
    addr: String,
    path: PathBuf,
    base: Option<String>,
    started: Instant,
    session: Mutex<Option<([u8; 32], Instant)>>,
}
pub async fn serve(addr: SocketAddr, path: PathBuf, base: Option<String>) -> io::Result<()> {
    check(addr)?;
    let listener = tokio::net::TcpListener::bind(addr).await?;
    let db = Connection::open(&path).map_err(io::Error::other)?;
    db.execute_batch("CREATE TABLE IF NOT EXISTS local_admin(singleton INTEGER PRIMARY KEY CHECK(singleton=1),addr TEXT,login_hash BLOB,expires INTEGER)").map_err(io::Error::other)?;
    db.execute(
        "INSERT OR REPLACE INTO local_admin(singleton,addr) VALUES(1,?)",
        [addr.to_string()],
    )
    .map_err(io::Error::other)?;
    drop(db);
    let a = Admin {
        addr: addr.to_string(),
        path,
        base,
        started: Instant::now(),
        session: Mutex::new(None),
    };
    axum::serve(
        listener,
        Router::new().fallback(handle).with_state(Arc::new(a)),
    )
    .await
}
async fn handle(State(a): State<Arc<Admin>>, req: Request) -> Response {
    let mut r = route(a, req).await.unwrap_or_else(|s| s.into_response());
    for (k, v) in [
        ("cache-control", "no-store"),
        ("referrer-policy", "no-referrer"),
        ("x-content-type-options", "nosniff"),
        (
            "content-security-policy",
            "default-src 'none'; script-src 'self'; style-src 'self'; img-src data:; connect-src 'self'; frame-ancestors 'none'; base-uri 'none'; form-action 'none'",
        ),
    ] {
        r.headers_mut().insert(k, v.parse().unwrap());
    }
    r
}
async fn route(a: Arc<Admin>, req: Request) -> std::result::Result<Response, S> {
    let (p, b) = req.into_parts();
    let header = |key: &str| {
        p.headers
            .get(key)
            .and_then(|s| s.to_str().ok())
            .unwrap_or("")
    };
    if header("host") != a.addr || p.uri.query().is_some() {
        return Err(S::FORBIDDEN);
    }
    if p.method == "GET" {
        let (mime, data) = match p.uri.path() {
            "/" => ("text/html; charset=utf-8", include_str!("admin.html")),
            "/admin.js" => ("text/javascript; charset=utf-8", include_str!("admin.js")),
            "/admin.css" => ("text/css; charset=utf-8", include_str!("admin.css")),
            _ => return Err(S::NOT_FOUND),
        };
        return Ok(([("content-type", mime)], data).into_response());
    }
    if p.method != "POST"
        || p.uri.path() != "/admin"
        || header("origin") != format!("http://{}", a.addr)
        || header("content-type") != "application/json"
    {
        return Err(S::FORBIDDEN);
    }
    let bytes = tokio::time::timeout(Duration::from_secs(5), axum::body::to_bytes(b, 4096))
        .await
        .map_err(|_| S::REQUEST_TIMEOUT)?
        .map_err(|_| S::BAD_REQUEST)?;
    let v: Value = serde_json::from_slice(&bytes).map_err(|_| S::BAD_REQUEST)?;
    let auth = digest(header("x-upass-admin"));
    let answer = tokio::task::spawn_blocking(move || dispatch(&a, &v, auth))
        .await
        .map_err(|_| S::INTERNAL_SERVER_ERROR)??;
    Ok(([("content-type", "application/json")], answer.to_string()).into_response())
}
fn dispatch(a: &Admin, v: &Value, auth: [u8; 32]) -> std::result::Result<Value, S> {
    let op = v["op"].as_str().ok_or(S::BAD_REQUEST)?;
    let mut guard = a.session.lock().map_err(|_| S::INTERNAL_SERVER_ERROR)?;
    if op == "login" {
        let code = v["code"]
            .as_str()
            .filter(|c| hex(c, 20))
            .ok_or(S::UNAUTHORIZED)?;
        let db = db::open(&a.path).map_err(|_| S::INTERNAL_SERVER_ERROR)?;
        if db.execute("UPDATE local_admin SET login_hash=NULL,expires=NULL WHERE singleton=1 AND login_hash=? AND expires>?",params![digest(code),now()]).map_err(|_|S::INTERNAL_SERVER_ERROR)?!=1{return Err(S::UNAUTHORIZED)}
        let secret = random::<32>();
        *guard = Some((digest(&secret), Instant::now()));
        return Ok(json!({"session":secret}));
    }
    if !guard.as_ref().is_some_and(|(key, start)| {
        start.elapsed() < Duration::from_secs(900) && bool::from(key.ct_eq(&auth))
    }) {
        return Err(S::UNAUTHORIZED);
    }
    if op == "logout" {
        *guard = None;
        return Ok(json!({}));
    }
    action(a, op, v).map_err(|e| match e {
        Error::Database => S::INTERNAL_SERVER_ERROR,
        Error::Invalid => S::BAD_REQUEST,
        _ => S::CONFLICT,
    })
}
#[test]
fn local_management_flow() {
    assert!(check("0.0.0.0:18766".parse().unwrap()).is_err());
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("test.db");
    let mut db = init(&path).unwrap();
    let (slot, key) = provision(&mut db, None).unwrap();
    let mut body = [0; 60];
    body[..8].copy_from_slice(b"UPASS\x02\r\n");
    publish(&mut db, &slot, &digest(&key), 0, &body, Some(5)).unwrap();
    let a = Admin {
        addr: DEFAULT.to_string(),
        path,
        base: Some("https://example.invalid".into()),
        started: Instant::now(),
        session: Mutex::new(None),
    };
    db.execute_batch("CREATE TABLE local_admin(singleton INTEGER PRIMARY KEY,addr TEXT,login_hash BLOB,expires INTEGER)").unwrap();
    let code = random::<10>();
    db.execute(
        "INSERT INTO local_admin VALUES(1,?,?,?)",
        params![a.addr, digest(&code), now() + 120],
    )
    .unwrap();
    let login = json!({"op":"login","code":code});
    let overview = json!({"op":"overview"});
    assert!(dispatch(&a, &overview, [0; 32]).is_err());
    let auth = digest(
        dispatch(&a, &login, [0; 32]).unwrap()["session"]
            .as_str()
            .unwrap(),
    );
    assert!(dispatch(&a, &login, [0; 32]).is_err());
    let call = |v: Value| dispatch(&a, &v, auth).unwrap();
    let qr = call(json!({"op":"create","slot":slot,"role":"reader"}));
    let invite = field(&qr, "invite").unwrap();
    let request = pair(
        &mut db,
        &slot,
        &digest(invite),
        "claim",
        &json!({"role":"reader","device":"Test","digest":"a".repeat(64)}),
    )
    .unwrap();
    let poll = call(json!({"op":"poll","slot":slot,"invite":invite}));
    assert_eq!(poll["device"], "Test");
    assert!(poll.get("code").is_none());
    let grant = call(json!({"op":"approve","slot":slot,"invite":invite,"code":request["code"]}));
    call(json!({"op":"account-create","name":"ci"}));
    assert!(
        dispatch(
            &a,
            &json!({"op":"account-disable","name":"ci","confirm":"other"}),
            auth
        )
        .is_err()
    );
    assert_eq!(
        call(overview.clone())["accounts"][0]["disabled_at"],
        Value::Null
    );
    call(json!({"op":"account-disable","name":"ci","confirm":"ci"}));
    let list = call(overview.clone());
    assert_eq!(list["events"][0]["action"], "disabled");
    assert!(list["accounts"][0]["disabled_at"].is_number());
    assert!(!list.to_string().contains(&key));
    assert_eq!(list["slots"][0]["items"], 5);
    assert!(list["slots"][0]["modified"].is_number());
    assert_eq!(list["devices"][0]["id"], grant["id"]);
    call(json!({"op":"revoke","slot":slot,"id":grant["id"]}));
    assert_eq!(call(overview.clone())["devices"], json!([]));
    db.execute_batch("INSERT INTO service_inventory VALUES('fixture','task',1,9999999999,NULL); INSERT INTO service_grants VALUES('fixture',X'00',9999999999)").unwrap();
    call(json!({"op":"withdraw","id":"fixture"}));
    assert!(call(overview.clone())["grants"][0]["revoked"].is_number());
    let (other, _) = provision(&mut db, None).unwrap();
    call(json!({"op":"create","slot":slot,"role":"reader"}));
    let member = add(&db, &slot, &digest("test-reader"), "reader").unwrap();
    mark(&db, Some(member)).unwrap();
    let mut delete = json!({"op":"delete-vault","slot":slot,"confirm":"wrong","rev":1});
    assert!(dispatch(&a, &delete, auth).is_err());
    delete["confirm"] = json!(slot);
    delete["rev"] = json!(0);
    assert!(dispatch(&a, &delete, auth).is_err());
    assert!(owner(&db, &slot).is_ok());
    delete["rev"] = json!(1);
    let result = call(delete.clone());
    assert!(dispatch(&a, &delete, auth).is_err());
    assert!(owner(&db, &other).is_ok());
    assert!(owner(&db, &slot).is_err());
    for table in ["versions", "members", "device_sync", "invites"] {
        assert_eq!(
            db.query_row(&format!("SELECT count(*) FROM {table}"), [], |r| r
                .get::<_, i64>(0))
                .unwrap(),
            0
        );
    }
    let archive = Connection::open(field(&result, "backup").unwrap()).unwrap();
    assert_eq!(
        archive
            .query_row(
                "SELECT body FROM versions WHERE slot=? AND rev=1",
                [&slot],
                |r| r.get::<_, Vec<u8>>(0)
            )
            .unwrap(),
        body
    );
    call(json!({"op":"logout"}));
    assert!(dispatch(&a, &overview, auth).is_err());
}
// Archive only this slot's encrypted history, never the server's credentials or grants.
fn delete_vault(db: &mut Connection, path: &std::path::Path, v: &Value) -> Result<Value> {
    let slot = field(v, "slot")?;
    if !hex(slot, 32) || field(v, "confirm")? != slot {
        return Err(Error::Invalid);
    }
    let tx = db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    let (_, head) = owner(&tx, slot)?;
    if v["rev"].as_i64() != Some(head) {
        return Err(Error::Conflict);
    }
    let dir = path
        .canonicalize()
        .map_err(|_| Error::Database)?
        .with_extension("deleted");
    std::fs::create_dir_all(&dir).map_err(|_| Error::Database)?;
    let tmp = tempfile::NamedTempFile::new_in(&dir).map_err(|_| Error::Database)?;
    let mut archive = Connection::open(tmp.path())?;
    let out = archive.transaction()?;
    out.execute_batch("CREATE TABLE versions(slot TEXT,rev INTEGER,body BLOB NOT NULL,PRIMARY KEY(slot,rev)); CREATE TABLE metadata(slot TEXT PRIMARY KEY,head INTEGER,deleted INTEGER);")?;
    out.execute(
        "INSERT INTO metadata VALUES(?,?,?)",
        params![slot, head, now()],
    )?;
    {
        let mut stmt = tx.prepare("SELECT rev,body FROM versions WHERE slot=? ORDER BY rev")?;
        let mut rows = stmt.query([slot])?;
        let mut latest = 0;
        while let Some(row) = rows.next()? {
            latest = row.get::<_, i64>(0)?;
            out.execute(
                "INSERT INTO versions VALUES(?,?,?)",
                params![slot, latest, row.get::<_, Vec<u8>>(1)?],
            )?;
        }
        if latest != head {
            return Err(Error::Conflict);
        }
    }
    out.commit()?;
    drop(archive);
    let dest = dir.join(format!("{slot}-{}-{}.sqlite", now(), random::<6>()));
    tmp.persist_noclobber(&dest)
        .map_err(|_| Error::Database)?
        .sync_all()
        .map_err(|_| Error::Database)?;
    #[cfg(unix)]
    std::fs::File::open(&dir)
        .and_then(|f| f.sync_all())
        .map_err(|_| Error::Database)?;
    for sql in [
        "DELETE FROM device_info WHERE id IN (SELECT id FROM members WHERE slot=?)",
        "DELETE FROM device_sync WHERE id IN (SELECT id FROM members WHERE slot=?)",
        "DELETE FROM members WHERE slot=?",
        "DELETE FROM invites WHERE slot=?",
        "DELETE FROM versions WHERE slot=?",
        "DELETE FROM vault_stats WHERE slot=?",
        "DELETE FROM slots WHERE id=?",
    ] {
        tx.execute(sql, [slot])?;
    }
    tx.commit()?;
    Ok(json!({"backup":dest}))
}
fn action(a: &Admin, op: &str, v: &Value) -> Result<Value> {
    let mut db = db::open(&a.path)?;
    if op == "delete-vault" {
        return delete_vault(&mut db, &a.path, v);
    }
    use accounts::Command;
    if op == "account-create" || op == "account-disable" {
        let name = field(v, "name")?.to_owned();
        let command = if op == "account-create" {
            Command::Create { name }
        } else {
            if field(v, "confirm")? != name {
                return Err(Error::Denied);
            }
            Command::Disable {
                name,
                confirm: true,
            }
        };
        return accounts::execute(&mut db, command);
    }
    if op == "overview" {
        let accounts = accounts::execute(&mut db, Command::List)?;
        let events = accounts::execute(&mut db, Command::Audit { name: None })?;
        let slots = db
            .prepare("SELECT id,head,items,modified FROM slots LEFT JOIN vault_stats ON slot=id AND rev=head ORDER BY id")?
            .query_map([], |r| {
                let id: String = r.get(0)?;
                Ok(json!({"id":id,"name":names::lookup(&a.path,&id),"rev":r.get::<_,i64>(1)?,"items":r.get::<_,Option<i64>>(2)?,"modified":r.get::<_,Option<i64>>(3)?}))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let devices=db.prepare("SELECT m.id,m.slot,m.role,d.name,s.last_sync FROM members m LEFT JOIN device_info d ON d.id=m.id LEFT JOIN device_sync s ON s.id=m.id ORDER BY s.last_sync DESC")?.query_map([],|r|Ok(json!({"id":r.get::<_,String>(0)?,"slot":r.get::<_,String>(1)?,"role":r.get::<_,String>(2)?,"name":r.get::<_,Option<String>>(3)?,"last":r.get::<_,Option<i64>>(4)?})))?.collect::<rusqlite::Result<Vec<_>>>()?;
        let mut grants = accounts::inventory(&db, now())?;
        for g in &mut grants {
            g["created"] = g["registered_at"].take();
            g["expires"] = g["expires_at"].take();
            g["revoked"] = g["revoked_at"].take();
        }
        return Ok(
            json!({"accounts":accounts,"events":events,"slots":slots,"devices":devices,"grants":grants,"now":now(),"version":env!("CARGO_PKG_VERSION"),"uptime":a.started.elapsed().as_secs(),"bytes":a.path.metadata().map_err(|_|Error::Database)?.len(),"base":a.base}),
        );
    }
    if op == "withdraw" {
        let id = field(v, "id")?;
        let tx = db.transaction()?;
        if tx.execute("DELETE FROM service_grants WHERE id=?", [id])? != 1 {
            return Err(Error::Conflict);
        }
        tx.execute(
            "UPDATE service_inventory SET revoked=? WHERE id=?",
            params![now(), id],
        )?;
        tx.commit()?;
        return Ok(json!({}));
    }
    let slot = field(v, "slot")?;
    let (auth, _) = owner(&db, slot)?;
    match op {
        "rename" => {
            let name = field(v, "name")?;
            if !names::valid(name) {
                return Err(Error::Invalid);
            }
            for id in db
                .prepare("SELECT id FROM slots WHERE id<>?")?
                .query_map([slot], |r| r.get::<_, String>(0))?
            {
                if names::lookup(&a.path, &id?).as_deref() == Some(name) {
                    return Err(Error::Conflict);
                }
            }
            names::save(&a.path, slot, "alias", name).map_err(|_| Error::Database)?;
            Ok(json!({}))
        }
        "create" => {
            let base = origin(a.base.as_deref().ok_or(Error::Invalid)?)?;
            let role = field(v, "role")?;
            let invite = pair(&mut db, slot, &auth, op, v)?;
            let key = field(&invite, "invite")?;
            let link = format!("{base}/v1/vaults/{slot}#invite={key}&role={role}");
            let svg = qrcode::QrCode::new(&link)
                .map_err(|_| Error::Invalid)?
                .render::<qrcode::render::svg::Color>()
                .module_dimensions(5, 5)
                .build();
            Ok(
                json!({"link":link,"invite":key,"svg":data_encoding::BASE64.encode(svg.as_bytes()),"expires":invite["expires"]}),
            )
        }
        "poll" => {
            let device = db
                .query_row(
                    "SELECT device FROM invites WHERE slot=? AND auth=? AND expires>? AND owner=?",
                    params![slot, digest(field(v, "invite")?), now(), auth],
                    |r| r.get::<_, Option<String>>(0),
                )
                .optional()?
                .ok_or(Error::Conflict)?;
            Ok(json!({"device":device,"now":now()}))
        }
        "approve" | "cancel" | "revoke" => pair(&mut db, slot, &auth, op, v),
        _ => Err(Error::Invalid),
    }
}
