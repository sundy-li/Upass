//! Launcher requests carry a destination only. The GUI decides whether to issue
//! a single-use askpass ticket; remembered choices never contain the password.
use super::*;
use crate::{privacy, ui::*, vault};
use nsh_core::prelude::*;
use std::{cell::Cell, rc::Rc};

pub(super) fn request(t: &Target) -> io::Result<Option<Zeroizing<Vec<u8>>>> {
    let mut s = connect_peer("approve.sock")?;
    json_line(&mut s, t)?;
    s.set_read_timeout(Some(GRANT + Duration::from_secs(2)))?;
    let reply = line(&mut s)?;
    if reply.as_slice() == b"PASS" {
        return Ok(None);
    }
    Ok(Some(Zeroizing::new(
        reply.strip_prefix(b"OK ").ok_or_else(bad)?.to_vec(),
    )))
}
#[derive(Clone, PartialEq, Eq)]
struct Shell {
    parent: i32,
    started: (u64, u64),
    sid: i32,
    tty: u32,
}
fn shell(pid: i32) -> io::Result<Shell> {
    let p = parent(pid)?;
    let mut b = mem::MaybeUninit::<libc::proc_bsdinfo>::uninit();
    let n = mem::size_of_val(&b) as i32;
    if unsafe { libc::proc_pidinfo(p, libc::PROC_PIDTBSDINFO, 0, b.as_mut_ptr().cast(), n) } != n {
        return Err(bad());
    }
    let b = unsafe { b.assume_init() };
    Ok(Shell {
        parent: p,
        started: (b.pbi_start_tvsec, b.pbi_start_tvusec),
        sid: unsafe { libc::getsid(pid) },
        tty: b.e_tdev,
    })
}
#[derive(Clone, PartialEq, Eq)]
struct Scope {
    shell: Shell,
    target: Target,
    entry: u64,
    epoch: u64,
    rev: u64,
}
#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub enum Choice {
    #[default]
    Lock,
    Once,
    Hours(u16),
}
impl Choice {
    pub(crate) fn expiry(self, now: Instant) -> Option<Option<Instant>> {
        match self {
            Self::Once => None,
            Self::Lock => Some(None),
            Self::Hours(n) if (1..=168).contains(&n) => {
                Some(Some(now + Duration::from_secs(3600 * u64::from(n))))
            }
            _ => None,
        }
    }
}
struct Permit {
    scope: Scope,
    expires: Option<Instant>,
}
impl Permit {
    fn valid(&self, now: Instant) -> bool {
        self.expires.is_none_or(|t| now < t)
    }
}
pub struct Prompt {
    socket: RefCell<UnixStream>,
    pid: i32,
    shell: Shell,
    target: Target,
    epoch: u64,
    rev: u64,
    generation: u64,
    vault: String,
    until: Instant,
}
impl Prompt {
    fn live(&self, st: Store) -> bool {
        Instant::now() < self.until
            && self.epoch == st.epoch.get_untracked()
            && self.rev == st.rev.get_untracked()
            && self.generation == privacy::lock_generation()
            && self.vault == st.vault_name.get_untracked()
            && process_path(self.pid).ok()
                == env::current_exe().ok().and_then(|p| p.canonicalize().ok())
            && shell(self.pid).as_ref().ok() == Some(&self.shell)
    }
    fn scope(&self, st: Store) -> Option<Scope> {
        Some(Scope {
            shell: self.shell.clone(),
            target: self.target.clone(),
            entry: matches(st, &self.target)?,
            epoch: st.epoch.get_untracked(),
            rev: st.rev.get_untracked(),
        })
    }
}
pub struct Broker {
    listener: UnixListener,
    path: PathBuf,
    _guard: fs::File,
    allowed: RefCell<Vec<Permit>>,
}
impl Drop for Broker {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}
impl Broker {
    pub fn start() -> io::Result<Self> {
        let (listener, path, _guard) = bind_private("approve.sock", "approve.lock")?;
        Ok(Self {
            listener,
            path,
            _guard,
            allowed: RefCell::default(),
        })
    }
    pub fn clear(&self) {
        self.allowed.borrow_mut().clear()
    }
    pub fn poll(&self, st: Store) {
        self.allowed.borrow_mut().retain(|a| {
            a.valid(Instant::now())
                && a.scope.epoch == st.epoch.get_untracked()
                && a.scope.rev == st.rev.get_untracked()
        });
        if let Some(p) = st.password_prompt.get_untracked()
            && !p.live(st)
        {
            deny(st, &p)
        }
        if let Ok((mut s, _)) = self.listener.accept() {
            let _ = self.accept(st, &mut s);
        }
    }
    fn accept(&self, st: Store, s: &mut UnixStream) -> io::Result<()> {
        timeout(s)?;
        let pid = peer(s)?;
        if process_path(pid)? != env::current_exe()?.canonicalize()? {
            return Err(bad());
        }
        let target: Target = serde_json::from_slice(&line(s)?)?;
        if Target::new(&target.user, &target.host, target.port).as_ref() != Some(&target) {
            return Err(bad());
        }
        if st.session.with_untracked(Option::is_some)
            && (st.read(|v| v.is_demo()) || matches(st, &target).is_none())
        {
            return s.write_all(b"PASS\n");
        }
        if st.password_prompt.with_untracked(Option::is_some)
            || st.ssh_grant.with_untracked(Option::is_some)
        {
            return s.write_all(b"NO\n");
        }
        let p = Rc::new(Prompt {
            socket: RefCell::new(s.try_clone()?),
            pid,
            shell: shell(pid)?,
            target,
            epoch: st.epoch.get_untracked(),
            rev: st.rev.get_untracked(),
            generation: privacy::lock_generation(),
            vault: st.vault_name.get_untracked(),
            until: Instant::now() + GRANT,
        });
        if let Some(scope) = p.scope(st) {
            let cached = self
                .allowed
                .borrow()
                .iter()
                .find(|a| a.scope == scope && a.valid(Instant::now()))
                .map(|a| a.expires);
            if let Some(expires) = cached {
                return self.issue(st, &p, scope, expires);
            }
        }
        st.password_prompt.set(Some(p));
        unsafe extern "C" {
            fn up_agent_focus();
        }
        unsafe { up_agent_focus() };
        Ok(())
    }
    fn issue(
        &self,
        st: Store,
        p: &Prompt,
        scope: Scope,
        expires: Option<Instant>,
    ) -> io::Result<()> {
        if privacy::expired() {
            st.lock();
            return Err(bad());
        }
        let e = st.entry(scope.entry).ok_or_else(bad)?;
        let mut g = Grant::arm(st, &e)?;
        if let Some(limit) = expires {
            if limit <= Instant::now() {
                return Err(bad());
            }
            g.until = g.until.min(limit)
        }
        g.issue(p.pid, &mut p.socket.borrow_mut())?;
        st.ssh_grant.set(Some(Rc::new(g)));
        Ok(())
    }
}
fn current(st: Store, p: &Rc<Prompt>) -> bool {
    st.password_prompt
        .with_untracked(|v| v.as_ref().is_some_and(|v| Rc::ptr_eq(p, v)))
}
pub fn deny(st: Store, p: &Rc<Prompt>) {
    if current(st, p) {
        let _ = p.socket.borrow_mut().write_all(b"NO\n");
        st.password_prompt.set(None);
    }
}
pub(crate) fn approve(
    st: Store,
    p: &Rc<Prompt>,
    choice: Choice,
    unlocked: Option<vault::Session>,
) -> bool {
    if !current(st, p) || !p.live(st) {
        return false;
    }
    if let Some(s) = unlocked {
        if s.is_demo()
            || s.data
                .entries
                .iter()
                .filter(|e| Target::entry(e).as_ref() == Some(&p.target))
                .count()
                != 1
        {
            deny(st, p);
            return false;
        }
        // Clear a stale idle latch only after successful authentication. Never
        // consume a screen/sleep transition occurring during that authentication.
        let _ = privacy::expired();
        if p.generation != privacy::lock_generation() {
            deny(st, p);
            return false;
        }
        st.begin(s);
    }
    let Some(scope) = p.scope(st) else {
        deny(st, p);
        return false;
    };
    let Some(b) = st.password_broker.get_untracked() else {
        return false;
    };
    let expiry = choice.expiry(Instant::now());
    if b.issue(st, p, scope.clone(), expiry.flatten()).is_err() {
        deny(st, p);
        return false;
    }
    if let Some(expires) = expiry {
        b.allowed.borrow_mut().push(Permit { scope, expires });
    }
    st.password_prompt.set(None);
    true
}
#[test]
fn choice_deadlines_are_absolute_and_bounded() {
    let now = Instant::now();
    assert_eq!(Choice::default().expiry(now), Some(None));
    assert_eq!(Choice::Once.expiry(now), None);
    assert_eq!(
        Choice::Hours(3).expiry(now),
        Some(Some(now + Duration::from_secs(10800)))
    );
    assert_eq!(Choice::Hours(0).expiry(now), None);
    assert_eq!(Choice::Hours(169).expiry(now), None);
}
pub fn form(st: Store, p: Rc<Prompt>) -> impl IntoElement {
    let mode = signal(0u8);
    let hours = signal("1".to_owned());
    let err = signal(String::new());
    let pass = signal(String::new());
    let busy = Rc::new(Cell::new(false));
    let locked = st.session.with_untracked(Option::is_none);
    let path = st
        .root
        .get_untracked()
        .ok()
        .and_then(|r| crate::library::path(&r, &p.vault).ok());
    let bio = locked
        && path
            .as_ref()
            .is_some_and(|d| vault::enrolled(d) && crate::biometry::available());
    let request = p.clone();
    let submit = Rc::new(move |finger: bool| {
        if busy.get() || !current(st, &request) || !request.live(st) {
            return;
        }
        let choice = match mode.get_untracked() {
            0 => Choice::Lock,
            1 => Choice::Once,
            _ => match hours.get_untracked().trim().parse::<u16>() {
                Ok(n @ 1..=168) => Choice::Hours(n),
                _ => {
                    err.set("请输入 1–168 之间的整数小时。".into());
                    return;
                }
            },
        };
        if !locked {
            approve(st, &request, choice, None);
            return;
        }
        let Some(dir) = path.clone() else { return };
        let password = Zeroizing::new(pass.get_untracked());
        pass.set(String::new());
        busy.set(true);
        let b = busy.clone();
        let q = request.clone();
        spawn(async move {
            let r = blocking(move || {
                if finger {
                    vault::Session::unlock_biometric(&dir)
                } else {
                    vault::Session::unlock(&dir, &password)
                }
            })
            .await;
            b.set(false);
            if !current(st, &q) || !q.live(st) {
                return;
            }
            match r {
                Ok(Ok(s)) => {
                    approve(st, &q, choice, Some(s));
                }
                _ => {
                    err.try_set("验证未完成，请重试或取消。".into());
                }
            }
        });
    });
    let cancel = p.clone();
    let enter = submit.clone();
    let click = submit.clone();
    let mut v = card()
        .child(title(
            if locked {
                "解锁并允许 SSH 密码登录？"
            } else {
                "允许 SSH 密码登录？"
            },
            22.,
        ))
        .child(label(
            format!("{} · {}", p.vault, p.target.example()),
            17.,
            INK,
        ))
        .child(label(
            format!("仅此终端（PID {}），锁库即撤销。", p.shell.parent),
            14.,
            MUTED,
        ));
    for (i, t) in ["记住到锁库", "仅一次", "自定义小时"]
        .into_iter()
        .enumerate()
    {
        v = v.child(action(
            move || {
                format!(
                    "{} {}",
                    if mode.get() == i as u8 { "●" } else { "○" },
                    tr(t)
                )
            },
            false,
            move || mode.set(i as u8),
        ));
    }
    v = v.child(when(
        move || mode.get() == 2,
        move || named("小时（1–168）", field("小时", hours, false)),
    ));
    if locked {
        v = v.child(named(
            "Upass 主密码",
            field("输入主密码", pass, true).on_submit(move |_: &str| enter(false)),
        ))
    }
    v = v.child(label(move || err.get(), 13., ALERT)).child(
        row()
            .child(action("取消", false, move || deny(st, &cancel)))
            .child(action(
                if locked {
                    "用主密码解锁并允许"
                } else {
                    "允许登录"
                },
                true,
                move || click(false),
            )),
    );
    if bio {
        v = v.child(action("用 Touch ID 解锁并允许", false, move || {
            submit(true)
        }))
    }
    v
}
