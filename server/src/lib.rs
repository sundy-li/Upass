mod admin;
mod db;
mod http;
mod manage;
mod names;
use clap::ArgGroup;
use data_encoding::BASE64URL_NOPAD;
use db::*;
use rusqlite::{Connection, params};
use serde_json::{Value, json};
use std::{
    io::{self, IsTerminal, Read},
    net::SocketAddr,
    path::PathBuf,
};

#[derive(clap::Args)]
#[command(group=ArgGroup::new("slot_action").args(["provision","rotate","add_member"]))]
#[command(group=ArgGroup::new("action").args(["bind","pair","rotate","add_member","remove_member","service_list","service_revoke","service_grant","provision"]))]
#[command(args_conflicts_with_subcommands = true)]
pub struct Args {
    #[command(subcommand)]
    management: Option<manage::Management>,
    #[arg(long)]
    bind: Option<SocketAddr>,
    /// Local web administration (loopback only).
    #[arg(long, conflicts_with = "no_admin")]
    admin_bind: Option<SocketAddr>,
    #[arg(long)]
    no_admin: bool,
    #[arg(long)]
    provision: bool,
    #[arg(long)]
    #[arg(requires = "slot_action")]
    base_url: Option<String>,
    #[arg(long)]
    rotate: Option<String>,
    #[arg(long)]
    pair: Option<String>,
    #[arg(long)]
    add_member: Option<String>,
    #[arg(long)]
    remove_member: Option<String>,
    #[arg(long,default_value="reader",value_parser=["reader","editor"])]
    role: String,
    #[arg(long)]
    service_list: bool,
    #[arg(long)]
    service_revoke: Option<String>,
    #[arg(long)]
    service_grant: Option<PathBuf>,
    #[arg(long, requires = "service_grant")]
    task: Option<String>,
    #[arg(long,default_value_t=7,value_parser=clap::value_parser!(i64).range(1..=30))]
    days: i64,
}
impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{self:?}")
    }
}
impl std::error::Error for Error {}
type Run = std::result::Result<(), Box<dyn std::error::Error>>;
fn origin(s: &str) -> Result<&str> {
    let u = url::Url::parse(s).map_err(|_| Error::Invalid)?;
    if u.scheme() != "https"
        || u.host().is_none()
        || !u.username().is_empty()
        || u.password().is_some()
        || u.query().is_some()
        || u.fragment().is_some()
        || u.path() != "/"
        || s.contains(['@', '\\'])
        || s.chars().any(|c| c.is_whitespace() || c.is_control())
        || s.trim_end_matches('/')
            .strip_prefix("https://")
            .is_none_or(|v| v.contains('/'))
    {
        return Err(Error::Invalid);
    }
    Ok(s.trim_end_matches('/'))
}
fn terminal(db: &mut Connection, url: &str, role: &str) -> Run {
    if !io::stdin().is_terminal() || !io::stdout().is_terminal() {
        return Err("Interactive terminal required".into());
    }
    let (base, slot) = url.split_once("/v1/vaults/").ok_or(Error::Invalid)?;
    origin(base)?;
    if !hex(slot, 32) {
        return Err(Error::Invalid.into());
    }
    let auth = owner(db, slot)?.0;
    let created = pair(db, slot, &auth, "create", &json!({"role":role}))?;
    let invite = field(&created, "invite")?;
    let link = format!("{url}#invite={invite}&role={role}");
    let qr = qrcode::QrCode::new(&link)?
        .render::<qrcode::render::unicode::Dense1x2>()
        .module_dimensions(1, 1)
        .build();
    println!(
        "一次性配对链接（请保密） · {role} · 5 分钟有效\n{link}\n{qr}\n请用 Upass 扫码，输入新设备显示的六位码（回车取消）:"
    );
    let mut line = String::new();
    io::stdin().read_line(&mut line)?;
    let code = line.trim();
    if code.is_empty() {
        pair(db, slot, &auth, "cancel", &json!({"invite":invite}))?;
    } else {
        let answer = pair(
            db,
            slot,
            &auth,
            "approve",
            &json!({"invite":invite,"code":code}),
        )
        .inspect_err(|_| {
            let _ = pair(db, slot, &auth, "cancel", &json!({"invite":invite}));
        })?;
        println!(
            "配对已批准，请在新设备下载加密快照。设备 ID: {}",
            field(&answer, "id")?
        )
    }
    Ok(())
}
fn grants(db: &mut Connection, args: &Args) -> Run {
    let tx = db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    let time = now();
    if args.service_list {
        let mut stmt=tx.prepare("SELECT id,task,registered,expires,revoked FROM service_inventory ORDER BY expires DESC,id")?;
        let rows=stmt.query_map([],|r|{let end:i64=r.get(3)?;let revoked:Option<i64>=r.get(4)?;Ok(json!({"id":r.get::<_,String>(0)?,"task":r.get::<_,Option<String>>(1)?,"registered_at":r.get::<_,Option<i64>>(2)?,"expires_at":end,"revoked_at":revoked,"state":if revoked.is_some(){"revoked"}else if end<=time{"expired"}else{"active"}}))})?.collect::<rusqlite::Result<Vec<_>>>()?;
        println!("{}", serde_json::to_string_pretty(&rows)?);
        return Ok(());
    }
    let id = if let Some(id) = &args.service_revoke {
        if tx.execute("DELETE FROM service_grants WHERE id=?", [id])? != 1 {
            return Err(Error::Denied.into());
        }
        tx.execute(
            "UPDATE service_inventory SET revoked=? WHERE id=?",
            params![time, id],
        )?;
        id.clone()
    } else {
        let mut raw = vec![];
        std::fs::File::open(args.service_grant.as_ref().ok_or(Error::Invalid)?)?
            .take(180001)
            .read_to_end(&mut raw)?;
        if raw.len() > 180000
            || args.task.as_ref().is_some_and(|t| {
                t.is_empty()
                    || t.starts_with(' ')
                    || t.chars().count() > 64
                    || !t
                        .chars()
                        .all(|c| c.is_alphanumeric() || "_ .:-".contains(c))
            })
        {
            return Err(Error::Invalid.into());
        }
        let g: Value = serde_json::from_slice(&raw)?;
        let id = field(&g, "id")?;
        let blob = BASE64URL_NOPAD.decode(field(&g, "sealed")?.trim_end_matches('=').as_bytes())?;
        if g["version"] != 1 || !hex(id, 64) || !(28..=131072).contains(&blob.len()) {
            return Err(Error::Invalid.into());
        }
        let expires = time + 86400 * args.days;
        tx.execute(
            "INSERT INTO service_inventory VALUES(?,?,?,?,NULL)",
            params![id, args.task, time, expires],
        )?;
        tx.execute(
            "INSERT INTO service_grants VALUES(?,?,?)",
            params![id, blob, expires],
        )?;
        id.into()
    };
    tx.commit()?;
    println!("Grant ID: {id}");
    Ok(())
}
#[tokio::main]
pub async fn run(args: Args) -> Run {
    #[cfg(unix)]
    unsafe {
        libc::umask(0o077);
    }
    let (path, base) = manage::settings()?;
    if let Some(command) = args.management {
        return manage::manage(command, &path, base);
    }
    let mut db = init(&path)?;
    if !args.provision
        && args.rotate.is_none()
        && args.add_member.is_none()
        && args.remove_member.is_none()
        && args.pair.is_none()
        && !args.service_list
        && args.service_grant.is_none()
        && args.service_revoke.is_none()
    {
        let addr = args
            .bind
            .unwrap_or_else(|| SocketAddr::from(([127, 0, 0, 1], 18765)));
        drop(db);
        if args.no_admin {
            http::serve(addr, path).await?;
        } else {
            let local = args.admin_bind.unwrap_or(admin::DEFAULT);
            tokio::select! {r=http::serve(addr,path.clone())=>r?,r=admin::serve(local,path.clone(),base)=>r?}
        }
        return Ok(());
    }
    if let Some(url) = args.pair {
        return terminal(&mut db, &url, &args.role);
    }
    if args.service_list || args.service_grant.is_some() || args.service_revoke.is_some() {
        return grants(&mut db, &args);
    }
    if let Some(id) = args.remove_member {
        let tx = db.transaction()?;
        remove(&tx, None, &id)?;
        tx.commit()?;
        return Ok(());
    }
    let base = args
        .base_url
        .as_deref()
        .map(origin)
        .transpose()?
        .unwrap_or("");
    let (slot, token) = if let Some(slot) = args.add_member {
        let key = random::<32>();
        let id = add(&db, &slot, &digest(&key), &args.role)?;
        println!("Member ID: {id}");
        (slot, key)
    } else {
        provision(&mut db, args.rotate.as_deref())?
    };
    println!("Sync link (private): {base}/v1/vaults/{slot}#token={token}");
    Ok(())
}
