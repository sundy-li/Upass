use super::*;
use rusqlite::{OptionalExtension, Transaction, TransactionBehavior::Immediate};

#[derive(clap::Subcommand)]
pub enum Command {
    Create {
        name: String,
    },
    List,
    /// Permanently disable this account and revoke all its grants.
    Disable {
        name: String,
        #[arg(long, required = true)]
        confirm: bool,
    },
    /// Show up to 100 recent events, optionally for one account.
    Audit {
        name: Option<String>,
    },
}
fn event(tx: &Transaction, action: &str, name: Option<&str>, id: Option<&str>) -> Result<()> {
    tx.execute(
        "INSERT INTO service_events(at,action,account,grant_id) VALUES(?,?,?,?)",
        params![now(), action, name, id],
    )?;
    Ok(())
}
pub fn register(tx: &Transaction, id: &str, name: Option<&str>) -> Result<()> {
    if let Some(name) = name && tx.execute("INSERT INTO service_bindings SELECT ?,name FROM service_accounts WHERE name=? AND disabled IS NULL",params![id,name])?!=1 {return Err(Error::Denied)}
    event(tx, "registered", name, Some(id))
}
pub fn download(db: &mut Connection, id: &str, assertion: Option<&str>) -> Result<Vec<u8>> {
    let proof = oidc::verify(db, id, assertion)?;
    let tx = db.transaction_with_behavior(Immediate)?;
    oidc::consume(&tx, id, proof)?;
    let (blob,account)=tx.query_row("SELECT coalesce(p.sealed,g.sealed),b.account FROM service_grants g LEFT JOIN github_policy p ON p.grant_id=g.id JOIN service_inventory i ON i.id=g.id LEFT JOIN service_bindings b ON b.grant_id=g.id LEFT JOIN service_accounts a ON a.name=b.account WHERE g.id=? AND g.expires>? AND i.revoked IS NULL AND (b.grant_id IS NULL OR (a.name IS NOT NULL AND a.disabled IS NULL))",params![id,now()],|r|Ok((r.get(0)?,r.get::<_,Option<String>>(1)?))).optional()?.ok_or(Error::Denied)?;
    event(&tx, "download_authorized", account.as_deref(), Some(id))?;
    tx.commit()?;
    Ok(blob)
}
pub fn link(tx: &Transaction, new: &str, old: &str) -> Result<()> {
    let count=tx.execute("INSERT INTO service_rotations(new_id,old_id)
        SELECT n.grant_id,o.grant_id FROM service_bindings n JOIN service_bindings o ON n.account=o.account
        JOIN service_inventory i ON i.id=o.grant_id
        WHERE n.grant_id=? AND o.grant_id=? AND n.grant_id<>o.grant_id AND i.revoked IS NULL
        AND NOT EXISTS(SELECT repository_id,workflow_ref FROM github_policy WHERE grant_id=o.grant_id EXCEPT SELECT repository_id,workflow_ref FROM github_policy WHERE grant_id=n.grant_id)",
        params![new,old])?;
    if count != 1 {
        return Err(Error::Denied);
    }
    Ok(())
}

pub fn inventory(db: &Connection, time: i64) -> Result<Vec<Value>> {
    let mut stmt=db.prepare("SELECT i.id,i.task,i.registered,i.expires,i.revoked,b.account,e.last_access,r.old_id,p.repository_id,p.workflow_ref
        FROM service_inventory i LEFT JOIN service_bindings b ON b.grant_id=i.id
        LEFT JOIN (SELECT grant_id,max(at) last_access FROM service_events WHERE action='download_authorized' GROUP BY grant_id) e ON e.grant_id=i.id
        LEFT JOIN github_policy p ON p.grant_id=i.id LEFT JOIN service_rotations r ON r.new_id=i.id ORDER BY i.expires DESC,i.id")?;
    let rows=stmt.query_map([],|r|{
        let end:i64=r.get(3)?;
        let revoked:Option<i64>=r.get(4)?;
        let registered:Option<i64>=r.get(2)?;
        let last:Option<i64>=r.get(6)?;
        let state=if revoked.is_some(){"revoked"}else if end<=time{"expired"}else{"active"};
        let active=state=="active";
        Ok(json!({"id":r.get::<_,String>(0)?,"task":r.get::<_,Option<String>>(1)?,
            "account":r.get::<_,Option<String>>(5)?,"registered_at":registered,"expires_at":end,
            "revoked_at":revoked,"state":state,"last_access":last,"replaces":r.get::<_,Option<String>>(7)?,
            "github_repository_id":r.get::<_,Option<String>>(8)?,"github_workflow_ref":r.get::<_,Option<String>>(9)?,
            "expiring":active && end<=time+72*3600,
            "idle_review":active && last.or(registered).is_some_and(|t|t<=time-7*86400)}))
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

pub fn run(db: &mut Connection, command: Command) -> Run {
    println!("{}", serde_json::to_string_pretty(&execute(db, command)?)?);
    Ok(())
}
pub fn execute(db: &mut Connection, command: Command) -> Result<Value> {
    let tx = db.transaction_with_behavior(Immediate)?;
    let output = match command {
        Command::Create { name } => {
            if !(1..=64).contains(&name.len())
                || !name
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"._-".contains(&b))
                || !name.as_bytes()[0].is_ascii_alphanumeric()
            {
                return Err(Error::Invalid);
            }
            tx.execute(
                "INSERT INTO service_accounts(name,created) VALUES(?,?)",
                params![name, now()],
            )?;
            event(&tx, "created", Some(&name), None)?;
            json!({"created":name})
        }
        Command::Disable { name, confirm } => {
            let time = now();
            if !confirm
                || tx.execute(
                    "UPDATE service_accounts SET disabled=? WHERE name=? AND disabled IS NULL",
                    params![time, name],
                )? != 1
            {
                return Err(Error::Denied);
            }
            let count=tx.execute("DELETE FROM service_grants WHERE id IN (SELECT grant_id FROM service_bindings WHERE account=?)",[&name])?;
            tx.execute("UPDATE service_inventory SET revoked=? WHERE revoked IS NULL AND id IN (SELECT grant_id FROM service_bindings WHERE account=?)",params![time,name])?;
            event(&tx, "disabled", Some(&name), None)?;
            json!({"disabled":name,"revoked":count})
        }
        Command::List => {
            let mut q=tx.prepare("SELECT a.name,a.created,a.disabled,count(g.id),min(g.expires),e.last_access FROM service_accounts a LEFT JOIN (SELECT account,max(at) last_access FROM service_events WHERE action='download_authorized' GROUP BY account) e ON e.account=a.name LEFT JOIN service_bindings b ON b.account=a.name LEFT JOIN service_grants g ON g.id=b.grant_id AND g.expires>? GROUP BY a.name ORDER BY a.name")?;
            Value::Array(q.query_map([now()],|r|Ok(json!({"name":r.get::<_,String>(0)?,"created_at":r.get::<_,i64>(1)?,"disabled_at":r.get::<_,Option<i64>>(2)?,"last_access":r.get::<_,Option<i64>>(5)?,"active_grants":r.get::<_,i64>(3)?,"next_expiry":r.get::<_,Option<i64>>(4)?})))?.collect::<rusqlite::Result<_>>()?)
        }
        Command::Audit { name } => {
            let mut q=tx.prepare("SELECT seq,at,action,account,grant_id FROM service_events WHERE ?1 IS NULL OR account=?1 ORDER BY seq DESC LIMIT 100")?;
            Value::Array(q.query_map([name],|r|Ok(json!({"seq":r.get::<_,i64>(0)?,"at":r.get::<_,i64>(1)?,"action":r.get::<_,String>(2)?,"account":r.get::<_,Option<String>>(3)?,"grant_id":r.get::<_,Option<String>>(4)?})))?.collect::<rusqlite::Result<_>>()?)
        }
    };
    tx.commit()?;
    Ok(output)
}

#[test]
fn rotation_and_alert_boundaries() -> Run {
    let mut db = Connection::open_in_memory()?;
    db.execute_batch(include_str!("schema.sql"))?;
    let tx = db.transaction()?;
    tx.execute_batch("INSERT INTO service_inventory(id,registered,expires) VALUES('old',0,1259200),('new',999999,1259201),('other',0,1000000);
        INSERT INTO service_bindings VALUES('old','ci'),('new','ci'),('other','other');")?;
    assert!(link(&tx, "new", "other").is_err());
    assert!(link(&tx, "new", "new").is_err());
    link(&tx, "new", "old")?;
    let rows = inventory(&tx, 1000000)?;
    assert_eq!(rows[0]["replaces"], "old");
    assert_eq!(rows[0]["expiring"], false);
    assert_eq!(rows[1]["expiring"], true);
    assert_eq!(rows[1]["idle_review"], true);
    assert_eq!(rows[2]["state"], "expired");
    assert_eq!(rows[2]["idle_review"], false);
    Ok(())
}
#[test]
fn disable_is_scoped_and_permanent() -> Run {
    let mut db = Connection::open_in_memory()?;
    db.execute_batch(include_str!("schema.sql"))?;
    run(&mut db, Command::Create { name: "ci".into() })?;
    for id in ["one", "two", "legacy"] {
        let tx = db.transaction()?;
        tx.execute(
            "INSERT INTO service_inventory(id,expires) VALUES(?,9999999999)",
            [id],
        )?;
        tx.execute(
            "INSERT INTO service_grants VALUES(?,X'01',9999999999)",
            [id],
        )?;
        if id != "legacy" {
            register(&tx, id, Some("ci"))?;
        }
        tx.commit()?;
        download(&mut db, id, None)?;
    }
    assert!(execute(&mut db, Command::List)?[0]["last_access"].is_number());
    run(
        &mut db,
        Command::Disable {
            name: "ci".into(),
            confirm: true,
        },
    )?;
    for id in ["one", "two"] {
        assert!(matches!(download(&mut db, id, None), Err(Error::Denied)));
    }
    download(&mut db, "legacy", None)?;
    assert!(register(&db.transaction()?, "new", Some("ci")).is_err());
    assert_eq!(
        db.query_row(
            "SELECT count(*) FROM service_events WHERE action='revoked' AND account='ci'",
            [],
            |r| r.get::<_, i64>(0)
        )?,
        2
    );
    Ok(())
}
