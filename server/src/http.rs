use crate::db::*;
use axum::{
    Router,
    body::{Body, Bytes, to_bytes},
    extract::{Request, State},
    http::{HeaderMap, StatusCode as S},
    response::{IntoResponse, Response},
};
use data_encoding::HEXLOWER;
use rusqlite::{OptionalExtension, params};
use std::{net::SocketAddr, path::PathBuf, sync::Arc, time::Duration};
use tokio::sync::Semaphore;

pub async fn serve(addr: SocketAddr, path: PathBuf) -> std::io::Result<()> {
    let listener = tokio::net::TcpListener::bind(addr).await?;
    let app = Router::new()
        .fallback(handle)
        .with_state((path, Arc::new(Semaphore::new(8))));
    axum::serve(listener, app)
        .with_graceful_shutdown(async {
            #[cfg(unix)]
            {
                let mut term =
                    tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
                        .unwrap();
                tokio::select! {_=term.recv()=>(),_=tokio::signal::ctrl_c()=>()}
            }
            #[cfg(not(unix))]
            let _ = tokio::signal::ctrl_c().await;
        })
        .await
}
fn header<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    let mut values = headers.get_all(name).iter();
    let value = values.next()?.to_str().ok()?;
    values.next().is_none().then_some(value)
}
async fn handle(State((path, limit)): State<(PathBuf, Arc<Semaphore>)>, req: Request) -> Response {
    let mut out = match process(path, limit, req).await {
        Ok(r) => r,
        Err(s) => s.into_response(),
    };
    out.headers_mut()
        .insert("cache-control", "no-store".parse().unwrap());
    out
}
fn status(e: Error) -> S {
    match e {
        Error::Database => S::INTERNAL_SERVER_ERROR,
        Error::Conflict => S::CONFLICT,
        Error::ReadOnly => S::FORBIDDEN,
        Error::Denied => S::NOT_FOUND,
        Error::Invalid => S::BAD_REQUEST,
    }
}
fn reply(code: S, rev: Option<i64>, data: Vec<u8>) -> Response {
    let mut builder = Response::builder()
        .status(code)
        .header("content-type", "application/octet-stream");
    if let Some(n) = rev {
        builder = builder.header("etag", format!("\"{n}\""))
    }
    builder.body(Body::from(data)).unwrap()
}
async fn process(
    path: PathBuf,
    limit: Arc<Semaphore>,
    req: Request,
) -> std::result::Result<Response, S> {
    let (p, body) = req.into_parts();
    let h = &p.headers;
    let token = header(h, "authorization")
        .and_then(|v| v.strip_prefix("Bearer "))
        .filter(|v| hex(v, 64))
        .ok_or(S::NOT_FOUND)?;
    if p.uri.query().is_some() {
        return Err(S::NOT_FOUND);
    }
    let auth = digest(token);
    let service = p.uri.path() == "/v1/service";
    let (slot, op) = if service {
        ("", None)
    } else {
        let rest = p
            .uri
            .path()
            .strip_prefix("/v1/vaults/")
            .ok_or(S::NOT_FOUND)?;
        let (s, o) = rest
            .split_once("/pair/")
            .map_or((rest, None), |(s, o)| (s, Some(o)));
        if !hex(s, 32) {
            return Err(S::NOT_FOUND);
        }
        (s, o)
    };
    let permit = limit
        .try_acquire_owned()
        .map_err(|_| S::SERVICE_UNAVAILABLE)?;
    let items = header(h, "x-upass-items")
        .map(|s| s.parse::<u32>().map_err(|_| S::BAD_REQUEST))
        .transpose()?;
    let backfill = !service && op.is_none() && p.method == "POST" && items.is_some();
    let mut parent = None;
    let bytes = if op.is_some() || (!service && p.method == "PUT") {
        let len = header(h, "content-length")
            .and_then(|v| v.parse::<usize>().ok())
            .unwrap_or(0);
        if op.is_some() {
            if p.method != "POST"
                || header(h, "content-type") != Some("application/json")
                || !(2..=2048).contains(&len)
            {
                return Err(S::BAD_REQUEST);
            }
        } else {
            parent = Some(
                header(h, "if-match")
                    .and_then(|s| s.strip_prefix('"')?.strip_suffix('"'))
                    .filter(|s| {
                        s.len() <= 18
                            && (*s == "0" || !s.starts_with('0'))
                            && s.bytes().all(|c| c.is_ascii_digit())
                    })
                    .and_then(|s| s.parse().ok())
                    .ok_or(S::PRECONDITION_REQUIRED)?,
            );
            if header(h, "content-type") != Some("application/octet-stream") {
                return Err(S::UNSUPPORTED_MEDIA_TYPE);
            }
            if !(52..=16 * 1024 * 1024).contains(&len) {
                return Err(S::PAYLOAD_TOO_LARGE);
            }
        }
        let data = tokio::time::timeout(Duration::from_secs(30), to_bytes(body, len))
            .await
            .map_err(|_| S::REQUEST_TIMEOUT)?
            .map_err(|_| S::BAD_REQUEST)?;
        if data.len() != len {
            return Err(S::BAD_REQUEST);
        }
        data
    } else if backfill {
        parent = Some(
            header(h, "x-upass-revision")
                .and_then(|s| s.parse::<i64>().ok())
                .filter(|n| *n > 0)
                .ok_or(S::BAD_REQUEST)?,
        );
        Bytes::new()
    } else if p.method == "GET" {
        Bytes::new()
    } else {
        return Err(S::METHOD_NOT_ALLOWED);
    };
    let assertion = if service {
        header(h, "x-upass-oidc")
            .filter(|s| s.len() <= 16384)
            .map(str::to_owned)
    } else {
        None
    };
    let slot = slot.to_owned();
    let op = op.map(str::to_owned);
    let conditional = header(h, "if-none-match").map(str::to_owned);
    tokio::task::spawn_blocking(move || -> Result<Response> {
        let _permit = permit;
        let mut db = open(&path)?;
        if service {
            let blob = crate::accounts::download(&mut db,&HEXLOWER.encode(&auth),assertion.as_deref())?;
            return Ok(reply(S::OK, None, blob));
        }
        if let Some(op) = op {
            let v: serde_json::Value = serde_json::from_slice(&bytes).map_err(|_| Error::Denied)?;
            if !v
                .as_object()
                .is_some_and(|m| m.values().all(|s| s.is_string()))
            {
                return Err(Error::Denied);
            }
            let data = pair(&mut db, &slot, &auth, &op, &v).map_err(|e| {
                if matches!(e, Error::Invalid) {
                    Error::Denied
                } else {
                    e
                }
            })?;
            return Ok(([("content-type", "application/json")], data.to_string()).into_response());
        }
        if let Some(parent) = parent {
            if backfill {
                let tx=db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
                let (head,write,_)=access(&tx,&slot,&auth)?;
                if !write{return Err(Error::ReadOnly)}
                if head!=parent{return Err(Error::Conflict)}
                tx.execute("INSERT INTO vault_stats(slot,rev,items) VALUES(?,?,?) ON CONFLICT(slot) DO UPDATE SET items=excluded.items WHERE vault_stats.rev=excluded.rev AND vault_stats.items IS NULL",params![slot,head,items])?;
                tx.commit()?;
                return Ok(reply(S::NO_CONTENT,Some(head),vec![]))
            }
            let (n,modified) = publish(&mut db, &slot, &auth, parent, &bytes,items)?;
            let mut response=reply(S::NO_CONTENT, Some(n), vec![]);
            response.headers_mut().insert("x-upass-modified",modified.into());
            return Ok(response);
        }
        let tx = db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        let (head, write, id) = access(&tx, &slot, &auth)?;
        let (items,modified)=tx.query_row("SELECT items,modified FROM vault_stats WHERE slot=? AND rev=?",params![slot,head],|r|Ok((r.get::<_,Option<u32>>(0)?,r.get::<_,Option<i64>>(1)?))).optional()?.unwrap_or_default();
        let needs_count=write && head>0 && items.is_none();
        mark(&tx, id)?;
        let mut response = if head == 0 {
            reply(S::NO_CONTENT, Some(0), vec![])
        } else if !needs_count && conditional == Some(format!("\"{head}\"")) {
            reply(S::NOT_MODIFIED, Some(head), vec![])
        } else {
            let data = tx.query_row(
                "SELECT body FROM versions WHERE slot=? AND rev=?",
                params![slot, head],
                |r| r.get(0),
            )?;
            reply(S::OK, Some(head), data)
        };
        if let Some(time)=modified {response.headers_mut().insert("x-upass-modified",time.into());}
        if needs_count{response.headers_mut().insert("x-upass-needs-count","1".parse().unwrap());}
        tx.commit()?;
        Ok(response)
    })
    .await
    .map_err(|_| S::INTERNAL_SERVER_ERROR)?
    .map_err(status)
}
