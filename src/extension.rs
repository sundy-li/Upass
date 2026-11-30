//! Session-scoped Chrome bridge. Only the engine thread can touch the live vault.
use crate::{
    model::{Entry, Kind, Records, Result, website},
    state::Store,
    vault::Session,
};
use aes_gcm::{
    Aes256Gcm, KeyInit, Nonce,
    aead::{Aead, Payload},
};
use data_encoding::BASE64URL_NOPAD;
use rand::{RngCore, rngs::OsRng};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    io,
    net::{TcpListener, TcpStream},
    sync::{Arc, mpsc},
    time::{Duration, Instant},
};
use tungstenite::{
    Message,
    handshake::server::{Request, Response},
    protocol::WebSocketConfig,
};
use zeroize::Zeroizing;

#[cfg(test)]
mod tests;

#[cfg(not(test))]
const HOST: &str = "127.0.0.1:47631";
// The temporary browser fixture never connects to a running user's desktop vault.
#[cfg(test)]
const HOST: &str = "127.0.0.1:47632";
const EXT: &str = "chrome-extension://bljkeikdecochfageflegpljngdiimel";
const LIMIT: usize = 128 * 1024;
struct Job {
    challenge: [u8; 32],
    packet: tungstenite::Bytes,
    expires: Instant,
    reply: mpsc::Sender<Vec<u8>>,
}
pub struct Bridge {
    listener: TcpListener,
    key: Zeroizing<[u8; 32]>,
    workers: Arc<()>, // Count IO workers; they never receive keys or plaintext.
    tx: mpsc::Sender<Job>,
    rx: mpsc::Receiver<Job>,
}
impl Bridge {
    pub fn start() -> io::Result<Self> {
        let listener = TcpListener::bind(HOST)?;
        listener.set_nonblocking(true)?;
        let (tx, rx) = mpsc::channel();
        let mut key = Zeroizing::new([0; 32]);
        OsRng.fill_bytes(key.as_mut());
        Ok(Self {
            listener,
            tx,
            rx,
            key,
            workers: Arc::new(()),
        })
    }
    pub fn code(&self) -> Zeroizing<String> {
        Zeroizing::new(BASE64URL_NOPAD.encode(self.key.as_slice()))
    }
    pub fn poll(&self, st: Store) {
        self.service(|call| {
            st.session.with_untracked(|s| {
                let session = s.as_ref().ok_or("保管库已锁定。")?;
                let write = matches!(call.operation, Op::Save { .. });
                let answer = dispatch(&mut session.borrow_mut(), call)?;
                if write {
                    #[cfg(target_os = "macos")]
                    let previous = st.rev.get_untracked();
                    st.rev.update(|r| *r += 1);
                    #[cfg(target_os = "macos")]
                    if let Some(agent) = st.agent.get_untracked() {
                        agent.after_entry_edit(
                            &session.borrow().data,
                            previous,
                            st.rev.get_untracked(),
                        );
                    }
                }
                Ok(answer)
            })
        });
    }
    fn service(&self, handle: impl FnOnce(Call) -> Result<Value>) {
        // One nonblocking accept and one vault operation per tick.
        if Arc::strong_count(&self.workers) <= 4
            && let Ok((stream, _)) = self.listener.accept()
        {
            let (worker, tx) = (self.workers.clone(), self.tx.clone());
            std::thread::spawn(move || {
                let _ = exchange(stream, tx);
                drop(worker);
            });
        }
        if let Ok(job) = self.rx.try_recv()
            && Instant::now() < job.expires
            && let Some(packet) =
                authenticated_reply(self.key.as_slice(), &job.challenge, &job.packet, handle)
        {
            let _ = job.reply.send(packet);
        }
    }
}
fn exchange(stream: TcpStream, queue: mpsc::Sender<Job>) -> Option<()> {
    let timeout = Some(Duration::from_secs(3));
    stream.set_nonblocking(false).ok()?;
    stream.set_read_timeout(timeout).ok()?;
    stream.set_write_timeout(timeout).ok()?;
    let config = WebSocketConfig::default()
        .max_message_size(Some(LIMIT))
        .max_frame_size(Some(LIMIT));
    #[expect(
        clippy::result_large_err,
        reason = "tungstenite fixes the handshake callback's HTTP response type"
    )]
    let mut ws = tungstenite::accept_hdr_with_config(
        stream,
        |req: &Request, res: Response| {
            if req.uri() == "/v1"
                && req.headers().get("Origin").and_then(|h| h.to_str().ok()) == Some(EXT)
                && req.headers().get("Host").and_then(|h| h.to_str().ok()) == Some(HOST)
            {
                Ok(res)
            } else {
                Err(tungstenite::http::Response::builder()
                    .status(403)
                    .body(None)
                    .unwrap())
            }
        },
        Some(config),
    )
    .ok()?;
    let mut challenge = [0; 32];
    OsRng.fill_bytes(&mut challenge);
    ws.send(Message::binary(challenge.to_vec())).ok()?;
    let Message::Binary(frame) = ws.read().ok()? else {
        return None;
    };
    let (tx, rx) = mpsc::channel();
    let wait = Duration::from_secs(3);
    queue
        .send(Job {
            challenge,
            packet: frame,
            expires: Instant::now() + wait,
            reply: tx,
        })
        .ok()?;
    ws.send(Message::binary(rx.recv_timeout(wait).ok()?)).ok()?;
    let _ = ws.close(None);
    Some(())
}
fn authenticated_reply(
    key: &[u8],
    challenge: &[u8; 32],
    frame: &[u8],
    handle: impl FnOnce(Call) -> Result<Value>,
) -> Option<Vec<u8>> {
    let (iv, ciphertext) = frame.split_at_checked(12)?;
    let cipher = Aes256Gcm::new_from_slice(key).ok()?;
    let mut aad = challenge.to_vec();
    aad.push(1);
    let plain = Zeroizing::new(
        cipher
            .decrypt(
                Nonce::from_slice(iv),
                Payload {
                    msg: ciphertext,
                    aad: &aad,
                },
            )
            .ok()?,
    );
    let result = serde_json::from_slice::<Call>(&plain)
        .map_err(|_| "请求格式不正确。")
        .and_then(handle);
    let reply = Zeroizing::new(
        serde_json::to_vec(&result.unwrap_or_else(|err| json!({"error":err}))).ok()?,
    );
    aad[32] = 2;
    aad.extend(iv);
    let mut nonce = [0; 12];
    OsRng.fill_bytes(&mut nonce);
    let mut packet = nonce.to_vec();
    packet.extend(
        cipher
            .encrypt(
                Nonce::from_slice(&nonce),
                Payload {
                    msg: &reply,
                    aad: &aad,
                },
            )
            .ok()?,
    );
    Some(packet)
}

#[derive(Deserialize)]
struct Call {
    origin: String,
    #[serde(flatten)]
    operation: Op,
}
#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "lowercase")]
enum Op {
    List,
    Get {
        id: String,
    },
    Fields {
        id: String,
    },
    Field {
        id: String,
        index: usize,
        name: String,
    },
    Otp {
        id: String,
    },
    Save {
        account: String,
        secret: String,
    },
}
fn https_origin(site: &str) -> Option<String> {
    let url = url::Url::parse(&website(site)?).ok()?;
    (url.scheme() == "https").then(|| url.origin().ascii_serialization())
}
fn matches(e: &Entry, origin: &str) -> bool {
    e.active()
        && matches!(e.kind, Kind::Login | Kind::Email)
        && https_origin(&e.extra).as_deref() == Some(origin)
}
fn dispatch(session: &mut Session, call: Call) -> Result<Value> {
    let origin = call.origin;
    if https_origin(&origin).as_deref() != Some(&origin) {
        return Err("需要完整的 HTTPS 来源。");
    }
    let entries = || session.data.entries.iter().filter(|e| matches(e, &origin));
    let entry = |id: &str| {
        id.parse()
            .ok()
            .and_then(|id| session.data.get(id))
            .filter(|e| matches(e, &origin))
            .ok_or("条目不再匹配当前站点。")
    };
    match call.operation {
        Op::List => {
            let rows: Vec<_> = entries()
                .take(65)
                .map(|e| {
                    json!({
                        "id": e.id.to_string(),
                        "title": e.title.chars().take(96).collect::<String>(),
                        "account": e.account.chars().take(96).collect::<String>()
                    })
                })
                .collect();
            if rows.len() > 64 {
                return Err("此站点匹配超过 64 项，请在桌面端整理。");
            }
            Ok(json!({"entries": rows}))
        }
        Op::Get { id } => {
            let e = entry(&id)?;
            Ok(json!({"account":e.account, "secret":e.secret, "warning":session.data.risk(e)}))
        }
        Op::Fields { id } => {
            let e = entry(&id)?;
            Ok(
                json!({"names":e.custom.iter().map(|f| &f.name).collect::<Vec<_>>(), "otp": !e.otp.is_empty()}),
            )
        }
        Op::Field { id, index, name } => {
            let field = entry(&id)?
                .custom
                .get(index)
                .filter(|f| f.name == name)
                .ok_or("保密字段已变化，请重新选择。");
            Ok(json!({"secret":field?.value}))
        }
        Op::Otp { id } => {
            let otp = crate::otp::Otp::parse(&entry(&id)?.otp)?;
            let now = chrono::Utc::now().timestamp() as u64;
            Ok(
                json!({"secret":otp.code(now), "until":(now - now % otp.period + otp.period) * 1000}),
            )
        }
        Op::Save { account, secret } => {
            if account.trim().is_empty() || secret.is_empty() {
                return Err("用户名和密码不能为空。");
            }
            if entries().any(|e| e.account == account) {
                return Err("此站点已保存同名账号；请在桌面端修改，原密码未覆盖。");
            }
            let mut e = Entry::blank(Kind::Login);
            e.title = origin.trim_start_matches("https://").into();
            e.extra = origin;
            e.account = account;
            e.secret = secret;
            session.transact(|r: &mut Records| r.put(e))?;
            Ok(json!({"saved": true}))
        }
    }
}
