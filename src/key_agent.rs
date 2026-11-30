//! Local macOS OpenSSH authentication agent. Accept only the system client,
//! one direct session binding per connection and SSH userauth payloads. No
//! key-loading/export, arbitrary signing, remote forwarding or password IPC.
use crate::{
    model::{Entry, Kind},
    ssh_socket::{bind_private, peer, process_path},
    state::Store,
};
use data_encoding::{BASE64, BASE64_NOPAD};
use sha2::{Digest, Sha256};
use std::{
    cell::RefCell,
    collections::HashMap,
    fs,
    io::{self, Read, Write},
    os::unix::net::{UnixListener, UnixStream},
    path::{Path, PathBuf},
    rc::Rc,
    time::{Duration, Instant},
};
const ALG: &[u8] = b"ssh-ed25519";
const MAX: usize = 65536;
const TTL: Duration = Duration::from_secs(90);
fn string(out: &mut Vec<u8>, v: &[u8]) {
    out.extend((v.len() as u32).to_be_bytes());
    out.extend(v)
}
fn take<'a>(r: &mut &'a [u8]) -> Option<&'a [u8]> {
    let (n, rest) = r.split_at_checked(4)?;
    let (v, rest) = rest.split_at_checked(u32::from_be_bytes(n.try_into().ok()?) as usize)?;
    *r = rest;
    Some(v)
}
fn blob(pubkey: &[u8; 32]) -> Vec<u8> {
    let mut b = Vec::new();
    string(&mut b, ALG);
    string(&mut b, pubkey);
    b
}
pub fn public(pubkey: &[u8; 32]) -> String {
    format!("ssh-ed25519 {}", BASE64.encode(&blob(pubkey)))
}
pub fn public_fingerprint(pubkey: &[u8; 32]) -> String {
    fingerprint(&blob(pubkey))
}
#[test]
fn public_fingerprint_matches_openssh() {
    assert_eq!(
        public_fingerprint(&std::array::from_fn(|i| i as u8)),
        "SHA256:ZkAslGjFiUHdGf/WUL8rQvkib4PTvQatUV0OUQSncCA"
    );
}
fn fingerprint(key: &[u8]) -> String {
    format!("SHA256:{}", BASE64_NOPAD.encode(&Sha256::digest(key)))
}
// Verify the host's exchange-hash signature, not just the client's claimed host key.
fn verify_binding(mut host: &[u8], sid: &[u8], mut proof: &[u8]) -> Option<()> {
    use ring::signature as s;
    let kind = take(&mut host)?;
    let alg = take(&mut proof)?;
    let sig = take(&mut proof)?;
    if !proof.is_empty() {
        return None;
    }
    match (kind, alg) {
        (b"ssh-ed25519", b"ssh-ed25519") => {
            s::UnparsedPublicKey::new(&s::ED25519, take(&mut host)?)
                .verify(sid, sig)
                .ok()?
        }
        (b"ssh-rsa", b"rsa-sha2-256" | b"rsa-sha2-512") => {
            let e = take(&mut host)?;
            let n = take(&mut host)?;
            let params = if alg == b"rsa-sha2-256" {
                &s::RSA_PKCS1_2048_8192_SHA256
            } else {
                &s::RSA_PKCS1_2048_8192_SHA512
            };
            s::RsaPublicKeyComponents {
                n: n.strip_prefix(&[0]).unwrap_or(n),
                e: e.strip_prefix(&[0]).unwrap_or(e),
            }
            .verify(params, sid, sig)
            .ok()?;
        }
        (b"ecdsa-sha2-nistp256", b"ecdsa-sha2-nistp256") => {
            if take(&mut host)? != b"nistp256" {
                return None;
            }
            let mut parts = sig;
            let mut fixed = [0; 64];
            for dst in fixed.chunks_mut(32) {
                let raw = take(&mut parts)?;
                let v = raw.strip_prefix(&[0]).unwrap_or(raw);
                let start = 32usize.checked_sub(v.len())?;
                dst[start..].copy_from_slice(v);
            }
            if !parts.is_empty() {
                return None;
            }
            s::UnparsedPublicKey::new(&s::ECDSA_P256_SHA256_FIXED, take(&mut host)?)
                .verify(sid, &fixed)
                .ok()?;
        }
        _ => return None,
    }
    host.is_empty().then_some(())
}
fn reply(s: &mut UnixStream, v: &[u8]) -> io::Result<()> {
    s.set_nonblocking(false)?;
    s.set_write_timeout(Some(Duration::from_millis(150)))?;
    s.write_all(&(v.len() as u32).to_be_bytes())?;
    s.write_all(v)?;
    s.set_nonblocking(true)
}
struct Client {
    s: UnixStream,
    pid: i32,
    ssh: bool,
    input: Vec<u8>,
    bound: Option<(Vec<u8>, Vec<u8>)>,
    until: Instant,
}
impl Client {
    fn frame(&mut self) -> io::Result<Option<Vec<u8>>> {
        let mut chunk = [0; 4096];
        if self.input.len() < 4
            || self.input.len()
                < 4 + u32::from_be_bytes(self.input[..4].try_into().unwrap()) as usize
        {
            match self.s.read(&mut chunk) {
                Ok(0) => return Err(io::ErrorKind::UnexpectedEof.into()),
                Ok(n) => self.input.extend(&chunk[..n]),
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => return Ok(None),
                Err(e) => return Err(e),
            }
        }
        if self.input.len() < 4 {
            return Ok(None);
        }
        let len = u32::from_be_bytes(self.input[..4].try_into().unwrap()) as usize;
        if len == 0 || len > MAX {
            return Err(io::ErrorKind::InvalidData.into());
        }
        if self.input.len() < 4 + len {
            return Ok(None);
        }
        let v = self.input[4..4 + len].to_vec();
        self.input.drain(..4 + len);
        Ok(Some(v))
    }
}
#[derive(Clone, PartialEq, Eq, Hash)]
struct Scope {
    origin: Origin,
    pubkey: [u8; 32],
    host: String,
    user: String,
    id: u64,
    key_nonce: [u8; 12],
    server_entry: bool,
}
impl Scope {
    fn destination(&self) -> crate::vault::ssh_trust::Destination<'_> {
        crate::vault::ssh_trust::Destination {
            id: self.id,
            public: &self.pubkey,
            nonce: &self.key_nonce,
            host: &self.host,
            user: &self.user,
        }
    }
    fn still_eligible(&self, records: &crate::model::Records) -> bool {
        records.get(self.id).is_some_and(|e| {
            eligible(e)
                && (e.kind == Kind::Server) == self.server_entry
                && (!self.server_entry || e.account == self.user)
                && e.agent_key
                    .as_ref()
                    .is_some_and(|k| k.public == self.pubkey && k.nonce == self.key_nonce)
        })
    }
}
#[derive(Clone, PartialEq, Eq, Hash)]
struct Origin {
    path: PathBuf,
    pid: i32,
    started: (u64, u64),
}
// Bind to the requesting app instance, or the direct parent (normally the
// shell). The short-lived ssh process is verified separately for every sign.
fn origin(client: i32) -> Option<Origin> {
    let mut pid = crate::ssh_socket::parent(client).ok()?;
    let mut fallback = None;
    for _ in 0..48 {
        if pid <= 1 {
            break;
        }
        let mut info = std::mem::MaybeUninit::<libc::proc_bsdinfo>::uninit();
        let n = std::mem::size_of::<libc::proc_bsdinfo>() as i32;
        if unsafe {
            libc::proc_pidinfo(pid, libc::PROC_PIDTBSDINFO, 0, info.as_mut_ptr().cast(), n)
        } != n
        {
            break;
        }
        let info = unsafe { info.assume_init() };
        let Ok(path) = process_path(pid) else { break };
        // Con's bundled `ghostty` is a symlink to con-cli. With ssh-terminfo
        // it spawns system ssh and has a new PID for each invocation. Attribute
        // it as if its caller had launched ssh directly. Do not trust a helper
        // name alone, or skip the actual con GUI process / another app instance.
        if path == Path::new("/Applications/con.app/Contents/MacOS/con-cli") {
            pid = info.pbi_ppid as i32;
            continue;
        }
        let app = path.components().any(|c| {
            Path::new(c.as_os_str())
                .extension()
                .is_some_and(|x| x == "app")
        });
        let orig = Origin {
            path,
            pid,
            started: (info.pbi_start_tvsec, info.pbi_start_tvusec),
        };
        // Ghostty's +ssh command can run the app executable as a new CLI
        // helper for each connection. Its launching shell is the stable scope.
        if app
            && orig.path.ends_with("Ghostty.app/Contents/MacOS/ghostty")
            && let Ok(path) = process_path(info.pbi_ppid as i32)
            && matches!(path.to_str(), Some("/bin/zsh" | "/bin/bash" | "/bin/sh"))
        {
            pid = info.pbi_ppid as i32;
            continue;
        }
        if app {
            return Some(orig);
        }
        if fallback.is_none() {
            fallback = Some(orig)
        }
        pid = info.pbi_ppid as i32;
    }
    fallback
}
pub struct Prompt {
    scope: Scope,
    rev: u64,
    data: Vec<u8>,
    pub title: String,
    pub auto_touch_attempted: std::cell::Cell<bool>,
    socket: RefCell<UnixStream>,
    pid: i32,
    until: Instant,
    generation: u64,
}
impl Prompt {
    pub fn signing_reason(&self) -> String {
        let source = self
            .scope
            .origin
            .path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy();
        if crate::preferences::english() {
            format!("Allow {source} to sign in as {}?", self.scope.user)
        } else {
            format!("允许 {source} 以 {} 登录？", self.scope.user)
        }
    }
    pub fn host_fingerprint(&self) -> &str {
        &self.scope.host
    }
    pub fn detail(&self) -> String {
        if crate::preferences::english() {
            return format!(
                "Requested by: {} (PID {})\nClient: /usr/bin/ssh\nAccount: {}\nServer host key: {}\nLogin public key: {}",
                self.scope.origin.path.display(),
                self.scope.origin.pid,
                self.scope.user,
                self.scope.host,
                public_fingerprint(&self.scope.pubkey)
            );
        }
        format!(
            "请求来源：{}（PID {}）\n客户端：/usr/bin/ssh\n账号：{}\n服务器主机密钥：{}\n登录公钥：{}",
            self.scope.origin.path.display(),
            self.scope.origin.pid,
            self.scope.user,
            self.scope.host,
            public_fingerprint(&self.scope.pubkey)
        )
    }
}
pub struct Agent {
    listener: UnixListener,
    path: PathBuf,
    _lock: fs::File,
    clients: RefCell<Vec<Client>>,
    allowed: RefCell<HashMap<Scope, Grant>>,
}
struct Grant {
    rev: u64,
    until: Option<Instant>,
}
impl Drop for Agent {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}
fn eligible(e: &Entry) -> bool {
    e.active() && matches!(e.kind, Kind::SshKey | Kind::Server) && e.agent_key.is_some()
}
impl Agent {
    pub fn start() -> io::Result<Self> {
        let (listener, path, lock) = bind_private("sign.sock", "sign.lock")?;
        Ok(Self {
            listener,
            path,
            _lock: lock,
            clients: RefCell::default(),
            allowed: RefCell::default(),
        })
    }
    // Carry only existing, still-valid grants across ordinary entry edits. Other
    // operations (e.g. password rotation or restoring a snapshot) fail closed.
    pub fn after_entry_edit(&self, records: &crate::model::Records, previous: u64, next: u64) {
        self.allowed.borrow_mut().retain(|s, grant| {
            if grant.rev != previous || !s.still_eligible(records) {
                return false;
            }
            grant.rev = next;
            true
        });
    }
    pub fn poll(&self, st: Store) {
        if let Some(p) = st.agent_prompt.get_untracked()
            && (p.until <= Instant::now()
                || p.rev != st.rev.get_untracked()
                || process_path(p.pid).ok().as_deref() != Some(Path::new("/usr/bin/ssh")))
        {
            deny(st, &p);
        }
        self.allowed.borrow_mut().retain(|_, grant| {
            grant.rev == st.rev.get_untracked() && live_until(grant.until, Instant::now())
        });
        let mut clients = self.clients.borrow_mut();
        if let Ok((s, _)) = self.listener.accept()
            && clients.len() < 12
            && let Ok(pid) = peer(&s)
            && let Ok(path) = process_path(pid)
            && (path == Path::new("/usr/bin/ssh") || path == Path::new("/usr/bin/ssh-add"))
            && s.set_nonblocking(true).is_ok()
        {
            clients.push(Client {
                s,
                pid,
                ssh: path == Path::new("/usr/bin/ssh"),
                input: Vec::new(),
                bound: None,
                until: Instant::now() + TTL,
            })
        }
        clients.retain_mut(|c| {
            if c.until <= Instant::now() {
                return false;
            }
            match c.frame() {
                Ok(None) => true,
                Ok(Some(frame)) => self.request(st, c, &frame),
                Err(_) => false,
            }
        });
    }
    fn request(&self, st: Store, c: &mut Client, frame: &[u8]) -> bool {
        let mut r = &frame[1..];
        match frame[0] {
            11 if r.is_empty() => {
                let keys = st.read(|s| {
                    s.data
                        .entries
                        .iter()
                        .filter(|e| eligible(e))
                        .take(64)
                        .map(|e| (blob(&e.agent_key.as_ref().unwrap().public), e.title.clone()))
                        .collect::<Vec<_>>()
                });
                let mut out = vec![12];
                out.extend((keys.len() as u32).to_be_bytes());
                for (b, t) in keys {
                    string(&mut out, &b);
                    string(&mut out, t.as_bytes())
                }
                reply(&mut c.s, &out).is_ok()
            }
            27 if c.ssh && c.bound.is_none() => {
                if take(&mut r) == Some(b"session-bind@openssh.com")
                    && let (Some(host), Some(sid), Some(sig)) =
                        (take(&mut r), take(&mut r), take(&mut r))
                    && !host.is_empty()
                    && (16..=64).contains(&sid.len())
                    && verify_binding(host, sid, sig).is_some()
                    && r == [0]
                {
                    // Only /usr/bin/ssh can supply this first, non-forwarded binding, after key exchange.
                    c.bound = Some((host.to_vec(), sid.to_vec()));
                    return reply(&mut c.s, &[6]).is_ok();
                }
                let _ = reply(&mut c.s, &[5]);
                false
            }
            13 if c.ssh => {
                if let Some(p) = self.parse_sign(st, c, r) {
                    let p = Rc::new(p);
                    let cached = self
                        .allowed
                        .borrow()
                        .get(&p.scope)
                        .is_some_and(|g| g.rev == p.rev && live_until(g.until, Instant::now()));
                    if cached || st.read(|s| s.trusts_destination(&p.scope.destination())) {
                        self.finish(st, &p, None);
                    } else if st.agent_prompt.with_untracked(Option::is_none) {
                        st.agent_prompt.set(Some(p));
                        unsafe { up_agent_focus() };
                    } else {
                        let _ = reply(&mut c.s, &[5]);
                    }
                } else {
                    let _ = reply(&mut c.s, &[5]);
                }
                false
            }
            _ => {
                let _ = reply(&mut c.s, &[5]);
                false
            }
        }
    }
    fn parse_sign(&self, st: Store, c: &Client, mut r: &[u8]) -> Option<Prompt> {
        let (host, sid) = c.bound.as_ref()?;
        let key = take(&mut r)?;
        let data = take(&mut r)?;
        if r != [0; 4] {
            return None;
        }
        let mut a = data;
        if take(&mut a)? != sid || *a.first()? != 50 {
            return None;
        }
        a = &a[1..];
        let user = std::str::from_utf8(take(&mut a)?).ok()?;
        if user.is_empty()
            || user.len() > 128
            || user.chars().any(char::is_control)
            || take(&mut a)? != b"ssh-connection"
        {
            return None;
        }
        let method = take(&mut a)?;
        if *a.first()? != 1 {
            return None;
        }
        a = &a[1..];
        if take(&mut a)? != ALG || take(&mut a)? != key {
            return None;
        }
        match method {
            b"publickey" => {}
            b"publickey-hostbound-v00@openssh.com" if take(&mut a)? == host => {}
            _ => return None,
        }
        if !a.is_empty() {
            return None;
        }
        let (id, title, pubkey, key_nonce, server_entry) = st.read(|s| {
            let mut m = s.data.entries.iter().filter(|e| {
                eligible(e)
                    && (e.kind == Kind::SshKey || e.account == user)
                    && blob(&e.agent_key.as_ref().unwrap().public) == key
            });
            let e = m.next()?;
            let k = e.agent_key.as_ref()?;
            m.next().is_none().then(|| {
                (
                    e.id,
                    e.title.clone(),
                    k.public,
                    k.nonce,
                    e.kind == Kind::Server,
                )
            })
        })?;
        Some(Prompt {
            scope: Scope {
                origin: origin(c.pid)?,
                id,
                key_nonce,
                server_entry,
                pubkey,
                user: user.into(),
                host: fingerprint(host),
            },
            rev: st.rev.get_untracked(),
            title,
            data: data.to_vec(),
            auto_touch_attempted: Default::default(),
            socket: RefCell::new(c.s.try_clone().ok()?),
            pid: c.pid,
            until: Instant::now() + TTL,
            generation: crate::privacy::lock_generation(),
        })
    }
    fn finish(&self, st: Store, p: &Prompt, remember: Option<Choice>) {
        let valid = p.until > Instant::now()
            && p.generation == crate::privacy::lock_generation()
            && p.rev == st.rev.get_untracked()
            && process_path(p.pid).ok().as_deref() == Some(Path::new("/usr/bin/ssh"))
            && origin(p.pid).as_ref() == Some(&p.scope.origin);
        if crate::privacy::expired() {
            st.lock();
            return;
        }
        if valid && let Some(sig) = st.read(|s| s.agent_sign(p.scope.id, &p.data).ok()) {
            let mut signed = Vec::new();
            string(&mut signed, ALG);
            string(&mut signed, &sig);
            let mut out = vec![14];
            string(&mut out, &signed);
            if reply(&mut p.socket.borrow_mut(), &out).is_err() {
                return;
            }
            if matches!(remember, Some(Choice::TrustedDestination)) {
                if let Some(Err(e)) =
                    st.read(|s| Some(s.remember_destination(&p.scope.destination())))
                {
                    st.say(e);
                }
            } else if let Some(expiry) = remember.and_then(|choice| choice.expiry(Instant::now())) {
                self.allowed.borrow_mut().insert(
                    p.scope.clone(),
                    Grant {
                        rev: p.rev,
                        until: expiry,
                    },
                );
            }
            return;
        }
        let _ = reply(&mut p.socket.borrow_mut(), &[5]);
    }
}
unsafe extern "C" {
    fn up_agent_focus();
}
pub fn deny(st: Store, p: &Rc<Prompt>) {
    if current(st, p) {
        let _ = reply(&mut p.socket.borrow_mut(), &[5]);
        st.agent_prompt.set(None);
    }
}
pub fn current(st: Store, p: &Rc<Prompt>) -> bool {
    st.agent_prompt
        .with_untracked(|s| s.as_ref().is_some_and(|q| Rc::ptr_eq(p, q)))
}
#[derive(Clone, Copy)]
pub enum Choice {
    Lock,
    Once,
    Hours(u16),
    TrustedDestination,
}
impl Choice {
    fn expiry(self, now: Instant) -> Option<Option<Instant>> {
        match self {
            Self::Lock => Some(None),
            Self::Hours(n @ 1..=168) => Some(Some(now + Duration::from_secs(3600 * u64::from(n)))),
            _ => None,
        }
    }
}
fn live_until(until: Option<Instant>, now: Instant) -> bool {
    until.is_none_or(|t| now < t)
}
#[test]
fn remembered_signature_has_a_fixed_deadline() {
    let start = Instant::now();
    let until = Choice::Hours(2).expiry(start).unwrap();
    for elapsed in [0, 4000, 7199] {
        assert!(live_until(until, start + Duration::from_secs(elapsed)));
    }
    assert!(!live_until(until, start + Duration::from_secs(7200)));
    assert!(live_until(
        Choice::Lock.expiry(start).unwrap(),
        start + Duration::from_secs(7200)
    ));
    assert!(Choice::Once.expiry(start).is_none());
}
pub fn approve_touch(
    st: Store,
    p: &Rc<Prompt>,
    enrollment: &[u8],
    key: &crate::biometry::Key,
    remember: Choice,
) {
    if !current(st, p)
        || st.prefs.get_untracked().ssh_signing != crate::preferences::SshSigning::TouchIdDirect
    {
        return;
    }
    if let Some(agent) = st.agent.get_untracked()
        && st.read(|s| s.verify_signing_touch(enrollment, key))
    {
        agent.finish(st, p, Some(remember));
        st.agent_prompt.set(None);
    } else {
        deny(st, p);
    }
}
pub fn approve(st: Store, p: &Rc<Prompt>, pass: &str, remember: Choice) {
    if !current(st, p) {
        return;
    }
    if let Some(agent) = st.agent.get_untracked() {
        if !st.read(|s| s.authorize_agent(pass).is_ok()) {
            st.say("验证失败，未签名。");
            deny(st, p);
            return;
        }
        agent.finish(st, p, Some(remember));
    }
    st.agent_prompt.set(None);
}
