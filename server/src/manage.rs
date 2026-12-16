use super::*;
use std::{io::Write, path::Path};

#[derive(clap::Subcommand)]
pub enum Management {
    /// Manage service accounts and inspect recent grant events.
    #[command(subcommand)]
    Account(accounts::Command),
    /// Open local admin and print a single-use login code (two minutes).
    Web {
        #[arg(long, default_value = "127.0.0.1:18766")]
        admin_bind: SocketAddr,
        #[arg(long)]
        no_open: bool,
    },
    /// Select a published vault and show a private five-minute QR invitation.
    Pair {
        #[arg(long)]
        vault: Option<String>,
        #[arg(long,value_parser=["reader","editor"])]
        role: Option<String>,
        #[arg(long)]
        base_url: Option<String>,
    },
    /// Check the local listener and show the configured database and origin.
    Status {
        #[arg(long, default_value = "127.0.0.1:18765")]
        bind: SocketAddr,
        #[arg(long, default_value = "127.0.0.1:18766")]
        admin_bind: SocketAddr,
    },
    /// List vault IDs and revisions, without credentials.
    Vaults,
    /// Set a local alias by full ID or unique prefix (at least eight characters).
    Rename { id: String, name: String },
    /// List independent device grants.
    Devices,
    /// Select and confirm a device to revoke.
    Revoke,
}
pub fn settings() -> std::result::Result<(PathBuf, Option<String>), Box<dyn std::error::Error>> {
    let explicit = std::env::var_os("UPASS_DB").map(PathBuf::from);
    let mut base = std::env::var("UPASS_BASE_URL").ok();
    let mut path = explicit.clone().unwrap_or_else(|| "sync.db".into());
    if let Some(home) = std::env::var_os("HOME") {
        let config = PathBuf::from(home).join(".config/upass/server.json");
        if config.try_exists()? && (explicit.is_none() || base.is_none()) {
            let v: Value = serde_json::from_slice(&std::fs::read(config)?)?;
            let configured = PathBuf::from(field(&v, "database")?);
            if !configured.is_absolute() {
                return Err("Expected absolute database path".into());
            }
            if explicit.is_none() {
                path = configured.clone()
            }
            if path == configured && base.is_none() {
                base = Some(field(&v, "base_url")?.to_owned())
            }
        }
    }
    Ok((path, base))
}
fn ask(prompt: &str) -> io::Result<String> {
    if !io::stdin().is_terminal() || !io::stdout().is_terminal() {
        return Err(io::Error::other("Interactive terminal required"));
    }
    print!("{prompt}");
    io::stdout().flush()?;
    let mut s = String::new();
    if io::stdin().read_line(&mut s)? == 0 {
        return Err(io::Error::other("Cancelled"));
    }
    Ok(s.trim().to_owned())
}
fn choose(
    prompt: &str,
    items: &[String],
) -> std::result::Result<Option<usize>, Box<dyn std::error::Error>> {
    if !io::stdin().is_terminal() || !io::stderr().is_terminal() {
        return Err("Interactive terminal required".into());
    }
    Ok(dialoguer::Select::new()
        .with_prompt(format!(
            "{prompt} · ↑↓ to select, Enter to confirm, Esc to cancel"
        ))
        .items(items)
        .default(0)
        .interact_opt()?)
}
fn resolve(
    slots: &[(String, i64)],
    names: &[Option<String>],
    query: &str,
    by_name: bool,
) -> std::result::Result<usize, &'static str> {
    let mut matches = slots.iter().enumerate().filter(|(i, (id, _))| {
        (query.len() >= 8 && id.starts_with(query))
            || (by_name && names[*i].as_deref() == Some(query))
    });
    let (i, _) = matches
        .next()
        .ok_or("Vault not found. Run `upass server vaults` to check the ID.")?;
    if matches.next().is_some() {
        return Err("Multiple matches. Use the full vault ID.");
    }
    Ok(i)
}
pub fn manage(action: Management, path: &Path, base: Option<String>) -> Run {
    use Management::*;
    if !path.is_file() {
        return Err("Database not found. Set UPASS_DB to the running server's database.".into());
    }
    let mut db = Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_WRITE)?;
    let published = matches!(action, Pair { .. });
    let slots = db
        .prepare("SELECT id,head FROM slots WHERE head>0 OR ?1 ORDER BY id")?
        .query_map([!published], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let names: Vec<_> = slots
        .iter()
        .map(|(id, _)| names::lookup(path, id))
        .collect();
    let label = |i: usize| names[i].as_deref().unwrap_or("Unnamed vault");
    match action {
        Account(command) => return accounts::run(&mut init(path)?, command),
        Rename { id, name } => {
            let i = resolve(&slots, &names, &id, false)?;
            if !names::valid(&name)
                || names
                    .iter()
                    .enumerate()
                    .any(|(j, n)| i != j && n.as_ref() == Some(&name))
            {
                return Err("Invalid name or name already in use.".into());
            }
            names::save(path, &slots[i].0, "alias", &name)?;
            println!("Local alias: {} · {name}", slots[i].0);
        }
        Web {
            admin_bind,
            no_open,
        } => admin::launch(&db, admin_bind, no_open)?,
        Status { bind, admin_bind } => {
            println!("Upass Server");
            for (label, addr) in [("Sync API", bind), ("Web Admin", admin_bind)] {
                if !addr.ip().is_loopback() {
                    return Err("Use a loopback address for local status checks".into());
                }
                let reachable =
                    std::net::TcpStream::connect_timeout(&addr, std::time::Duration::from_secs(1))
                        .is_ok();
                println!(
                    "{label}: http://{addr} · {}",
                    if reachable {
                        "Reachable"
                    } else {
                        "Unreachable"
                    }
                );
            }
            println!(
                "SQLite: {}\nHTTPS: {}\nVaults: {}",
                path.display(),
                base.as_deref().unwrap_or("Not configured"),
                slots.len()
            );
        }
        Vaults => {
            use rusqlite::OptionalExtension;
            let mut stats=db.prepare("SELECT items,datetime(modified,'unixepoch','localtime') FROM vault_stats WHERE slot=? AND rev=?")?;
            for (i, (id, head)) in slots.iter().enumerate() {
                let (items, modified) = stats
                    .query_row(params![id, head], |r| {
                        Ok((r.get::<_, Option<u32>>(0)?, r.get::<_, Option<String>>(1)?))
                    })
                    .optional()?
                    .unwrap_or_default();
                let count = if *head == 0 {
                    "0".into()
                } else {
                    items.map_or_else(|| "—".into(), |n| n.to_string())
                };
                let time = modified.as_deref().unwrap_or("—");
                println!(
                    "{} · {id} · v{head} · {} · Last modified: {time}{}",
                    label(i),
                    match count.as_str() {
                        "—" => "Records: unknown (sync with a current writer)".to_owned(),
                        "1" => "1 record".to_owned(),
                        _ => format!("{count} records"),
                    },
                    if *head == 0 { " (no snapshot yet)" } else { "" }
                )
            }
        }
        Pair {
            vault,
            role,
            base_url,
        } => {
            let url = base_url
                .or(base)
                .ok_or("Set UPASS_BASE_URL or use --base-url https://your-domain")?;
            let url = origin(&url)?;
            if slots.is_empty() {
                return Err("Upload an encrypted snapshot from the owner's device first.".into());
            }
            println!("Upass Server · {url}\nVaults available for pairing:");
            let idx = if let Some(id) = vault {
                resolve(&slots, &names, &id, true)?
            } else if slots.len() == 1 {
                0
            } else {
                let items = slots
                    .iter()
                    .enumerate()
                    .map(|(i, (id, head))| format!("{} · v{head} · {:.8}…", label(i), id))
                    .collect::<Vec<_>>();
                let Some(i) = choose("Select a vault", &items)? else {
                    return Ok(());
                };
                i
            };
            let (slot, head) = &slots[idx];
            println!("Selected: {} · {slot} · v{head}", label(idx));
            let role = match role.as_deref() {
                Some(r) => r,
                None => match choose("Access", &["Read only".into(), "Read and write".into()])? {
                    Some(0) => "reader",
                    Some(1) => "editor",
                    _ => return Ok(()),
                },
            };
            terminal(&mut db, &format!("{url}/v1/vaults/{slot}"), role)?;
        }
        Devices | Revoke => {
            let entries=db.prepare("SELECT m.id,m.slot,m.role,coalesce(d.name,'Legacy'),coalesce(datetime(s.last_sync,'unixepoch','localtime'),'-') FROM members m LEFT JOIN device_info d ON m.id=d.id LEFT JOIN device_sync s ON m.id=s.id ORDER BY m.slot,m.id")?.query_map([],|r|Ok((r.get::<_,String>(0)?,r.get::<_,String>(1)?,r.get::<_,String>(2)?,r.get::<_,String>(3)?,r.get::<_,String>(4)?)))?.collect::<rusqlite::Result<Vec<_>>>()?;
            if entries.is_empty() {
                println!("No individually authorized devices.");
                return Ok(());
            }
            for (i, (id, slot, role, name, last)) in entries.iter().enumerate() {
                println!(
                    "{}. {name:?} · {role} · Last sync: {last}\n   Vault: {slot} · Device: {id}",
                    i + 1
                )
            }
            if matches!(action, Revoke)
                && let Some(i) = choose(
                    "Select a device to revoke",
                    &entries
                        .iter()
                        .map(|(id, slot, _, name, _)| format!("{name:?} · {slot} · {id}"))
                        .collect::<Vec<_>>(),
                )?
            {
                let (id, slot, _, name, _) = &entries[i];
                if ask(&format!(
                    "Revoke access for {name:?} ({id})? Downloaded copies cannot be recalled. Type yes to confirm: "
                ))? == "yes"
                {
                    let tx = db.transaction()?;
                    remove(&tx, Some(slot), id)?;
                    tx.commit()?;
                    println!("Access revoked.")
                }
            }
        }
    }
    Ok(())
}
