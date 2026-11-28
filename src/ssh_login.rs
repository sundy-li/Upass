//! Explicit, one-login grants for the local system OpenSSH client. No terminal scraping.
mod alias;
pub mod approval;
use crate::{
    model::{Entry, Kind},
    state::Store,
};
use rand::{RngCore, rngs::OsRng};
use serde::{Deserialize, Serialize};
use std::{
    cell::RefCell,
    env, fs,
    io::{self, Read, Write},
    mem,
    os::unix::{
        fs::{DirBuilderExt, FileTypeExt, MetadataExt, OpenOptionsExt, PermissionsExt},
        io::AsRawFd,
        net::{UnixListener, UnixStream},
        process::CommandExt,
    },
    path::{Path, PathBuf},
    process::{Command, ExitCode},
    time::{Duration, Instant},
};
use zeroize::Zeroizing;
const SSH: &str = "/usr/bin/ssh";
const GRANT: Duration = Duration::from_secs(120);
const IO_TIMEOUT: Duration = Duration::from_millis(300);
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Target {
    user: String,
    host: String,
    port: u16,
}
impl Target {
    fn new(user: &str, host: &str, port: u16) -> Option<Self> {
        if port == 0
            || user.trim().is_empty()
            || user != user.trim()
            || host != host.trim()
            || super::ssh::command(host, user).is_err()
            || host.contains(['[', ']'])
            || (host.contains(':') && host.parse::<std::net::Ipv6Addr>().is_err())
        {
            return None;
        }
        Some(Self {
            user: user.trim().into(),
            host: host.trim().to_ascii_lowercase(),
            port,
        })
    }
    pub fn entry(e: &Entry) -> Option<Self> {
        if !e.active()
            || e.kind != Kind::Server
            || e.account.trim().is_empty()
            || e.secret.is_empty()
            || e.secret.len() > 1023
            || e.secret.contains(['\0', '\r', '\n'])
        {
            return None;
        }
        let cmd = super::ssh::command(&e.extra, &e.account).ok()?;
        let (opts, host) = cmd.split_once(" -- ")?;
        let port = if let Some(s) = opts.strip_prefix("ssh -p ") {
            s.split_ascii_whitespace().next()?.parse().ok()?
        } else {
            22
        };
        Self::new(&e.account, host, port)
    }
    fn cli(args: &[String]) -> Option<Self> {
        let (dest, port) = match args {
            [flag, user, sep, host] if flag == "-l" && sep == "--" => {
                return Self::new(user, host, 22);
            }
            [p, n, flag, user, sep, host] if p == "-p" && flag == "-l" && sep == "--" => {
                return Self::new(user, host, n.parse().ok()?);
            }
            [d] => (d, 22),
            [p, n, d] if p == "-p" => (d, n.parse::<u16>().ok()?),
            _ => return None,
        };
        let (user, host) = dest.split_once('@')?;
        let host = host
            .strip_prefix('[')
            .and_then(|h| h.strip_suffix(']'))
            .unwrap_or(host);
        Self::new(user, host, port)
    }
    pub fn example(&self) -> String {
        let p = if self.port == 22 {
            String::new()
        } else {
            format!("-p {} ", self.port)
        };
        format!("ssh {p}{}@{}", self.user, self.host)
    }
    fn password_prompt(&self, p: &str) -> bool {
        p.trim_end_matches(' ') == format!("{}@{}'s password:", self.user, self.host)
    }
}
fn root() -> io::Result<PathBuf> {
    let home = env::var_os("HOME").ok_or(io::ErrorKind::NotFound)?;
    Ok(PathBuf::from(home).join(".upass-ssh"))
}
fn bad() -> io::Error {
    io::ErrorKind::PermissionDenied.into()
}
fn timeout(s: &UnixStream) -> io::Result<()> {
    s.set_read_timeout(Some(IO_TIMEOUT))?;
    s.set_write_timeout(Some(IO_TIMEOUT))
}
fn json_line<T: Serialize>(s: &mut UnixStream, v: &T) -> io::Result<()> {
    serde_json::to_writer(&mut *s, v)?;
    s.write_all(b"\n")
}
fn line(s: &UnixStream) -> io::Result<Zeroizing<Vec<u8>>> {
    let mut buf = Zeroizing::new(Vec::with_capacity(4096));
    let mut chunk = Zeroizing::new([0u8; 256]);
    let mut reader = s;
    let deadline = Instant::now() + IO_TIMEOUT;
    while buf.len() < 4096 && Instant::now() < deadline {
        let n = reader.read(&mut *chunk)?;
        if n == 0 {
            return Err(bad());
        }
        let end = chunk[..n].iter().position(|&v| v == b'\n');
        buf.extend_from_slice(&chunk[..end.unwrap_or(n)]);
        if buf.len() > 4096 {
            return Err(bad());
        }
        if end.is_some() {
            return Ok(buf);
        }
    }
    Err(bad())
}
#[derive(Serialize, Deserialize)]
enum Request {
    Start(Target),
    Password { nonce: String, prompt: String },
}
struct Pending {
    pid: i32,
    nonce: String,
}
pub struct Grant {
    listener: UnixListener,
    socket: PathBuf,
    _guard: fs::File,
    pub id: u64,
    target: Target,
    until: Instant,
    pending: RefCell<Option<Pending>>,
    rev: u64,
}
impl Drop for Grant {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.socket);
    }
}
impl Grant {
    pub fn arm(st: Store, e: &Entry) -> io::Result<Self> {
        let t = Target::entry(e).ok_or_else(bad)?;
        if matches(st, &t) != Some(e.id) {
            return Err(bad());
        }
        let (listener, socket, guard) = bind_private("agent.sock", "agent.lock")?;
        let grant = Self {
            listener,
            socket,
            _guard: guard,
            id: e.id,
            target: t,
            until: Instant::now() + GRANT,
            pending: RefCell::new(None),
            rev: st.rev.get_untracked(),
        };
        Ok(grant)
    }
}
pub(crate) fn bind_private(
    name: &str,
    lock: &str,
) -> io::Result<(UnixListener, PathBuf, fs::File)> {
    let dir = root()?;
    match fs::DirBuilder::new().mode(0o700).create(&dir) {
        Ok(()) => {}
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
        Err(e) => return Err(e),
    }
    let m = dir.symlink_metadata()?;
    if !m.is_dir() || m.uid() != unsafe { libc::geteuid() } || m.permissions().mode() & 0o077 != 0 {
        return Err(bad());
    }
    let socket = dir.join(name);
    // Serialize owners, reclaim only stale sockets in the verified private directory.
    let guard = fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW)
        .open(dir.join(lock))?;
    fs2::FileExt::try_lock_exclusive(&guard)?;
    if let Ok(m) = socket.symlink_metadata() {
        if !m.file_type().is_socket() {
            return Err(bad());
        }
        fs::remove_file(&socket)?;
    }
    let listener = UnixListener::bind(&socket)?;
    listener.set_nonblocking(true)?;
    Ok((listener, socket, guard))
}
impl Grant {
    // True retires this grant. No secret is retained by the broker between calls.
    pub fn poll(&self, st: Store) -> bool {
        if Instant::now() >= self.until || st.rev.get_untracked() != self.rev {
            return true;
        }
        let Ok((mut s, _)) = self.listener.accept() else {
            return false;
        };
        let result = self.serve(st, &mut s);
        if result.is_err() {
            let _ = s.write_all(b"NO\n");
        }
        matches!(result, Ok(true))
    }
    fn issue(&self, pid: i32, s: &mut UnixStream) -> io::Result<()> {
        let mut bytes = [0; 32];
        OsRng.fill_bytes(&mut bytes);
        let nonce = data_encoding::HEXLOWER.encode(&bytes);
        let pins = root()?.parent().ok_or_else(bad)?.join(".ssh/known_hosts");
        let hello = serde_json::to_string(&(
            &nonce,
            pins.to_str().filter(|p| valid_pins(p)).ok_or_else(bad)?,
        ))?;
        writeln!(s, "OK {hello}")?;
        *self.pending.borrow_mut() = Some(Pending { pid, nonce });
        Ok(())
    }
    fn serve(&self, st: Store, s: &mut UnixStream) -> io::Result<bool> {
        timeout(s)?;
        let pid = peer(s)?;
        if process_path(pid)? != env::current_exe()?.canonicalize()? {
            return Err(bad());
        }
        let req: Request = serde_json::from_slice(&line(s)?)?;
        match req {
            Request::Start(t) => {
                if t != self.target
                    || matches(st, &t) != Some(self.id)
                    || self.pending.borrow().is_some()
                {
                    return Err(bad());
                }
                self.issue(pid, s)?;
                Ok(false)
            }
            Request::Password { nonce, prompt } => {
                let pending = self.pending.borrow();
                let p = pending.as_ref().ok_or_else(bad)?;
                if nonce != p.nonce
                    || parent(pid)? != p.pid
                    || process_path(p.pid)? != Path::new(SSH)
                    || !self.target.password_prompt(&prompt)
                    || matches(st, &self.target) != Some(self.id)
                {
                    return Err(bad());
                }
                drop(pending);
                self.pending.borrow_mut().take();
                if crate::privacy::expired() {
                    st.lock();
                    return Ok(true);
                }
                st.read(|v| {
                    v.data.get(self.id).map(|e| {
                        let _ = s.write_all(b"OK ");
                        let _ = s.write_all(e.secret.as_bytes());
                        let _ = s.write_all(b"\n");
                    })
                });
                Ok(true)
            }
        }
    }
}
fn matches(st: Store, t: &Target) -> Option<u64> {
    st.read(|s| {
        let mut it = s
            .data
            .entries
            .iter()
            .filter(|e| Target::entry(e).as_ref() == Some(t));
        let id = it.next()?.id;
        it.next().is_none().then_some(id)
    })
}
pub(crate) fn peer(s: &UnixStream) -> io::Result<i32> {
    unsafe {
        let (mut uid, mut gid) = (0, 0);
        if libc::getpeereid(s.as_raw_fd(), &mut uid, &mut gid) != 0 || uid != libc::geteuid() {
            return Err(bad());
        }
        let mut pid = 0i32;
        let mut size = mem::size_of::<i32>() as libc::socklen_t;
        if libc::getsockopt(
            s.as_raw_fd(),
            0,
            libc::LOCAL_PEERPID,
            (&mut pid as *mut i32).cast(),
            &mut size,
        ) != 0
            || pid <= 0
        {
            return Err(bad());
        }
        Ok(pid)
    }
}
pub(crate) fn parent(pid: i32) -> io::Result<i32> {
    let mut info = mem::MaybeUninit::<libc::proc_bsdinfo>::uninit();
    let n = mem::size_of::<libc::proc_bsdinfo>() as i32;
    unsafe {
        if libc::proc_pidinfo(pid, libc::PROC_PIDTBSDINFO, 0, info.as_mut_ptr().cast(), n) != n {
            return Err(bad());
        }
        Ok(info.assume_init().pbi_ppid as i32)
    }
}
pub(crate) fn process_path(pid: i32) -> io::Result<PathBuf> {
    let mut buf = [0u8; 4096];
    let n = unsafe { libc::proc_pidpath(pid, buf.as_mut_ptr().cast(), buf.len() as u32) };
    if n <= 0 {
        return Err(bad());
    }
    use std::os::unix::ffi::OsStrExt;
    Path::new(std::ffi::OsStr::from_bytes(&buf[..n as usize])).canonicalize()
}
fn call(req: Request) -> io::Result<Zeroizing<Vec<u8>>> {
    let mut s = connect_peer("agent.sock")?;
    json_line(&mut s, &req)?;
    let answer = line(&s)?;
    let data = answer.strip_prefix(b"OK ").ok_or_else(bad)?;
    Ok(Zeroizing::new(data.to_vec()))
}
fn connect_peer(name: &str) -> io::Result<UnixStream> {
    let s = UnixStream::connect(root()?.join(name))?;
    timeout(&s)?;
    if process_path(peer(&s)?)? != env::current_exe()?.canonicalize()? {
        return Err(bad());
    }
    Ok(s)
}
fn valid_pins(path: &str) -> bool {
    Path::new(path).is_absolute()
        && !path
            .chars()
            .any(|c| c.is_control() || matches!(c, '"' | '\\' | '%' | '$' | '\''))
}
fn protected(t: &Target, pins: &str, transport: &alias::Transport) -> Command {
    let mut c = Command::new(SSH);
    transport.apply(&mut c);
    c.args([
        "-F",
        "/dev/null",
        "-o",
        "StrictHostKeyChecking=yes",
        "-o",
        "ForwardAgent=no",
        "-o",
        &format!("UserKnownHostsFile=\"{pins}\""),
        "-o",
        "UpdateHostKeys=no",
        "-o",
        "PreferredAuthentications=password",
        "-o",
        "NumberOfPasswordPrompts=1",
        "-p",
        &t.port.to_string(),
        "-l",
        &t.user,
        "--",
        &t.host,
    ]);
    c
}
/// Same signed executable in three modes. Only OpenSSH's child writes a password to its pipe.
pub fn cli() -> Option<ExitCode> {
    cli_with_config(None)
}
// The standalone QA probe supplies its own ssh config for both discovery and fallback.
pub(crate) fn cli_with_config(config: Option<&Path>) -> Option<ExitCode> {
    let args: Vec<_> = env::args_os().skip(1).collect();
    if env::var_os("UPASS_SSH_NONCE").is_some() {
        let ok = (|| -> io::Result<()> {
            if args.len() != 1 || process_path(unsafe { libc::getppid() })? != Path::new(SSH) {
                return Err(bad());
            }
            let answer = call(Request::Password {
                nonce: env::var("UPASS_SSH_NONCE").map_err(|_| bad())?,
                prompt: args[0].to_str().ok_or_else(bad)?.into(),
            })?;
            let mut out = io::stdout().lock();
            out.write_all(&answer)?;
            out.write_all(b"\n")
        })();
        return Some(if ok.is_ok() {
            ExitCode::SUCCESS
        } else {
            ExitCode::FAILURE
        });
    }
    if args.first().and_then(|s| s.to_str()) != Some("--ssh") {
        return None;
    }
    let rest = &args[1..];
    let strings = rest
        .iter()
        .map(|s| s.to_str().map(str::to_owned))
        .collect::<Option<Vec<_>>>();
    // Only strip standalone OpenSSH verbosity flags before the destination.
    // All other option shapes retain the previous matching/fallback rules.
    let args = strings.as_deref().unwrap_or_default();
    let (verbose, args) = args.split_at(
        args.iter()
            .take_while(|s| matches!(s.as_str(), "-v" | "-vv" | "-vvv"))
            .count(),
    );
    let target = (|| {
        let dir = root().ok()?;
        (dir.join("agent.sock").exists() || dir.join("approve.sock").exists()).then_some(())?;
        if let [dest] = args {
            let host = dest
                .rsplit('@')
                .next()?
                .trim_start_matches('[')
                .trim_end_matches(']');
            if host.parse::<std::net::IpAddr>().is_err() {
                return alias::resolve(dest, config);
            }
        }
        Target::cli(args).map(|t| (t, alias::Transport::default()))
    })();
    let authorization = target.as_ref().and_then(|(t, _)| {
        if let Ok(n) = call(Request::Start(t.clone())) {
            return Some(Ok(n));
        }
        if !root().ok()?.join("approve.sock").exists() {
            return None;
        }
        match approval::request(t) {
            Ok(None) => None,
            Ok(Some(n)) => Some(Ok(n)),
            Err(e) => Some(Err(e)),
        }
    });
    if matches!(authorization, Some(Err(_))) {
        eprintln!("Upass：密码授权已取消、过期或暂不可用，未连接服务器。");
        return Some(ExitCode::FAILURE);
    }
    if let Some((t, transport)) = target
        && let Some(Ok(n)) = authorization
        && let Ok((nonce, pins)) = serde_json::from_slice::<(String, String)>(&n)
        && nonce.len() == 64
        && valid_pins(&pins)
    {
        if let Ok(exe) = env::current_exe() {
            eprintln!("Upass：已匹配一次性授权；本次连接严格校验主机密钥，不转发 SSH agent。");
            let base = protected(&t, &pins, &transport);
            let err = Command::new(base.get_program())
                .args(verbose)
                .args(base.get_args())
                .env("LC_ALL", "C")
                .env("SSH_ASKPASS", exe)
                .env("SSH_ASKPASS_REQUIRE", "force")
                .env("UPASS_SSH_NONCE", nonce)
                .exec();
            eprintln!("Upass: {err}");
        }
        return Some(ExitCode::FAILURE);
    }
    let mut plain = Command::new(SSH);
    if let Some(path) = config {
        plain.arg("-F").arg(path);
    }
    let err = plain.args(rest).exec();
    eprintln!("Upass: {err}");
    Some(ExitCode::FAILURE)
}

pub fn setup_command() -> Option<String> {
    let p = env::current_exe().ok()?;
    let s = p.to_str()?;
    if s.chars().any(char::is_control) {
        return None;
    }
    Some(format!(
        "ssh() {{ '{}' --ssh \"$@\"; }}",
        s.replace('\'', "'\\''")
    ))
}
