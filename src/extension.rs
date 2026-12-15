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
    trusted: bool,
    enrolling: bool,
    enrolled: std::cell::OnceCell<Zeroizing<[u8; 32]>>,
    locked: bool,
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
            trusted: false,
            enrolling: false,
            enrolled: Default::default(),
            locked: false,
            listener,
            tx,
            rx,
            key,
            workers: Arc::new(()),
        })
    }
    pub(crate) fn trust(mut self, key: Zeroizing<[u8; 32]>) -> Self {
        self.key = key;
        self.trusted = true;
        self
    }
    pub(crate) fn enrollment(mut self) -> Self {
        self.enrolling = true;
        self
    }
    pub(crate) fn is_trusted(&self) -> bool {
        self.trusted || self.enrolled.get().is_some()
    }
    fn active_key(&self) -> &[u8; 32] {
        self.enrolled.get().unwrap_or(&self.key)
    }
    // New queues isolate outstanding pre-lock work. Keep only a domain-separated
    // wake key, never the unlocked bridge key or a Session reference.
    pub(crate) fn park(&self) -> Option<Self> {
        use sha2::{Digest, Sha256};
        if !self.is_trusted() || self.locked {
            return None;
        }
        let key = Sha256::new()
            .chain_update(b"Upass browser wake v1\0")
            .chain_update(self.active_key())
            .finalize()
            .into();
        let (tx, rx) = mpsc::channel();
        Some(Self {
            listener: self.listener.try_clone().ok()?,
            key: Zeroizing::new(key),
            trusted: true,
            enrolling: false,
            enrolled: Default::default(),
            locked: true,
            workers: Arc::new(()),
            tx,
            rx,
        })
    }
    pub fn code(&self) -> Zeroizing<String> {
        assert!(!self.is_trusted());
        Zeroizing::new(format!(
            "{}{}",
            if self.enrolling { "T1." } else { "" },
            BASE64URL_NOPAD.encode(self.key.as_slice())
        ))
    }
    fn handle_session(&self, session: &mut Session, call: Call) -> Result<Value> {
        if self.locked {
            return Err("保管库已锁定。");
        }
        if self.enrolling && self.enrolled.get().is_none() {
            if !matches!(call.operation, Op::Enroll) {
                return Err("请使用新版扩展完成信任配对。");
            }
            let key = session.enroll_browser()?;
            let ticket = BASE64URL_NOPAD.encode(key.as_slice());
            self.enrolled.set(key).map_err(|_| "配对已完成。")?;
            return Ok(json!({"ticket":ticket}));
        }
        dispatch(session, call)
    }
    pub fn poll(&self, st: Store, focus: impl FnOnce()) {
        self.service(|call| {
            if self.locked {
                if matches!(call.operation, Op::Focus) && st.session.with_untracked(Option::is_none)
                {
                    focus();
                }
                return Ok(json!({"locked":true}));
            }
            st.session.with_untracked(|s| {
                let session = s.as_ref().ok_or("保管库已锁定。")?;
                let write = matches!(call.operation, Op::Save { .. } | Op::Update { .. });
                if matches!(call.operation, Op::Update { .. })
                    && st.inspector.get_untracked() != crate::state::Inspector::Detail
                {
                    return Err("请先完成桌面端的编辑。");
                }
                let enroll = matches!(call.operation, Op::Enroll);
                let answer = self.handle_session(&mut session.borrow_mut(), call)?;
                #[cfg(target_os = "macos")]
                if enroll || write {
                    st.proxy.set(None);
                }
                if enroll {
                    st.rev.update(|r| *r += 1);
                }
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
            let locked = self.locked;
            let (worker, tx) = (self.workers.clone(), self.tx.clone());
            std::thread::spawn(move || {
                let _ = exchange(stream, tx, locked);
                drop(worker);
            });
        }
        if let Ok(job) = self.rx.try_recv()
            && Instant::now() < job.expires
            && let Some(packet) =
                authenticated_reply(self.active_key(), &job.challenge, &job.packet, handle)
        {
            let _ = job.reply.send(packet);
        }
    }
}
fn exchange(stream: TcpStream, queue: mpsc::Sender<Job>, locked: bool) -> Option<()> {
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
    let mut greeting = Vec::new();
    if locked {
        greeting.push(1);
    }
    greeting.extend(challenge);
    ws.send(Message::binary(greeting)).ok()?;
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
    Enroll,
    Status,
    Focus,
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
    Update {
        id: String,
        account: String,
        previous: String,
        secret: String,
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
        Op::Enroll => Err("请在桌面端选择信任浏览器。"),
        Op::Status | Op::Focus => Ok(json!({"locked":false})),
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
        Op::Update {
            id,
            account,
            previous,
            secret,
        } => {
            let mut e = entry(&id)?.clone();
            if secret.is_empty() || e.account != account || e.secret != previous {
                return Err("条目或表单已变化，未更新。");
            }
            e.secret = secret;
            session.transact(|r| r.put(e))?;
            Ok(json!({"saved":true}))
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
