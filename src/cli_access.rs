//! macOS CLI access. No saved CLI session or listener in the desktop app.
use crate::{
    library,
    model::{Access, Records, Result},
    ssh_socket,
    state::Store,
    transfer::Ticket,
    vault,
};
use nsh_core::prelude::*;
use std::{
    collections::BTreeMap,
    ffi::{CStr, CString},
    fs,
    io::{Read, Write},
    os::unix::net::UnixStream,
    path::PathBuf,
    time::{Duration, Instant},
};
use zeroize::Zeroizing;

mod audit;
mod receipt;
pub use receipt::ServiceSource;
pub(crate) mod proxy;
pub use audit::audit;

type Fields = BTreeMap<String, String>;
type Values = Zeroizing<Vec<(String, String)>>;
const BAD: &str = "CLI request refused, expired, or not authorized.";
const IO: &str =
    "CLI connection unavailable. Use the matching upass and Upass.app in the same delivery folder.";
const LIMIT: usize = 96 * 1024;
unsafe extern "C" {
    fn readpassphrase(
        prompt: *const std::ffi::c_char,
        buf: *mut std::ffi::c_char,
        size: usize,
        flags: i32,
    ) -> *mut std::ffi::c_char;
    fn up_cli_verify_peer(fd: i32) -> bool;
    fn up_cli_approve(reason: *const std::ffi::c_char) -> bool;
}
fn open(name: Option<&str>) -> Result<vault::Session> {
    let dir = library::path(&vault::home()?, name.unwrap_or(library::PERSONAL))?;
    if !vault::exists(&dir) {
        return Err("Vault does not exist.");
    }
    let mut buf = Zeroizing::new(vec![0u8; 65536]);
    // RPP_REQUIRE_TTY; never read the master password from stdin, argv, or env.
    let p = unsafe {
        readpassphrase(
            c"Upass master password: ".as_ptr(),
            buf.as_mut_ptr().cast(),
            buf.len(),
            2,
        )
    };
    if p.is_null() {
        return Err("Interactive terminal required.");
    }
    let pass = unsafe { CStr::from_ptr(p) }.to_str().map_err(|_| BAD)?;
    vault::Session::unlock(&dir, pass)
}
pub fn pair(name: Option<&str>, role: &str) -> Result<()> {
    if !matches!(role, "reader" | "editor") {
        return Err(BAD);
    }
    crate::hosted_sync::pair::terminal(&open(name)?, role)
}
pub(crate) fn verify_pair() -> bool {
    unsafe { up_cli_approve(c"Upass: 管理本库配对设备 / Manage paired devices".as_ptr()) }
}
pub fn list(name: Option<&str>) -> Result<Vec<(String, String)>> {
    Ok(open(name)?
        .data
        .entries
        .iter()
        .filter(|e| e.active())
        .map(|e| (e.id.to_string(), e.title.clone()))
        .collect())
}
/// Import only after the CLI has previewed the selected file. Existing references
/// must resolve in this vault; never turn a reference into another secret.
pub fn import_project(
    name: Option<&str>,
    title: &str,
    values: &[(String, String)],
    existing: &Fields,
) -> Result<Fields> {
    use crate::model::{CustomField, Entry, Kind};
    let mut s = open(name)?;
    if !existing.is_empty() {
        resolve(&s.data, existing)?;
    }
    if values.is_empty() || values.len() + existing.len() > 8 {
        return Err(BAD);
    }
    let mut e = Entry::blank(Kind::Note);
    e.title = title.to_owned();
    let mut refs = existing.clone();
    for (key, value) in values {
        if value.is_empty()
            || value.contains('\0')
            || refs
                .insert(key.clone(), format!("upass://{}/custom/{key}", e.id))
                .is_some()
        {
            return Err(BAD);
        }
        e.automation.insert(format!("custom/{key}"), Access::Local);
        e.custom.push(CustomField {
            name: key.clone(),
            value: value.clone(),
        });
    }
    if s.data.get(e.id).is_some() {
        return Err(BAD);
    }
    s.transact(|r| r.put(e))?;
    let saved = resolve(&s.data, &refs)?;
    if !values.iter().all(|v| saved.contains(v)) {
        return Err(BAD);
    }
    Ok(refs)
}
pub fn standalone(name: Option<&str>, references: &Fields) -> Result<Values> {
    resolve(&open(name)?.data, references)
}
fn resolve(data: &Records, refs: &Fields) -> Result<Values> {
    resolve_for(data, refs, Access::Local)
}
fn resolve_for(data: &Records, refs: &Fields, purpose: Access) -> Result<Values> {
    if refs.is_empty() || refs.len() > 8 {
        return Err(BAD);
    }
    let mut out = Zeroizing::new(Vec::new());
    for (name, r) in refs {
        let (id, field) = r
            .strip_prefix("upass://")
            .and_then(|r| r.split_once('/'))
            .ok_or(BAD)?;
        let id = id.parse::<u64>().map_err(|_| BAD)?;
        let e = data
            .entries
            .iter()
            .find(|e| e.active() && e.id == id)
            .ok_or("Active item not found.")?;
        if !e.automation_access(field).permits(purpose) {
            return Err(
                "Access denied by field policy. Review Automation access in the item editor.",
            );
        }
        let value = match field {
            "username" => &e.account,
            "password" if e.kind.credentials() => &e.secret,
            f if f.starts_with("custom/") => {
                let mut m = e.custom.iter().filter(|v| v.name == f[7..]);
                let v = m.next().ok_or(BAD)?;
                if m.next().is_some() {
                    return Err(BAD);
                }
                &v.value
            }
            _ => return Err(BAD),
        };
        if value.is_empty() || value.contains('\0') {
            return Err(BAD);
        }
        out.push((name.clone(), value.clone()));
    }
    Ok(out)
}
#[test]
fn automation_policy_is_enforced_per_field_and_purpose() {
    use crate::model::{CustomField, Entry, Kind};
    let mut e = Entry::blank(Kind::Login);
    e.id = 1;
    e.secret = "fixture".into();
    e.account = "sample".into();
    e.tags = "CI".into();
    let old = serde_json::to_value(&e).unwrap();
    assert!(old.get("automation").is_none());
    let mut data = Records::default();
    data.entries.push(serde_json::from_value(old).unwrap());
    let refs = Fields::from([("TEST".into(), "upass://1/password".into())]);
    for (policy, expected) in [
        (Access::Private, [false, false, false]),
        (Access::Local, [true, false, false]),
        (Access::Shareable, [true, true, false]),
        (Access::ProxyOnly, [false, false, true]),
    ] {
        if policy != Access::Private {
            data.entries[0].automation.insert("password".into(), policy);
        }
        for (purpose, ok) in [Access::Local, Access::Shareable, Access::ProxyOnly]
            .into_iter()
            .zip(expected)
        {
            assert_eq!(resolve_for(&data, &refs, purpose).is_ok(), ok)
        }
    }
    let e = &mut data.entries[0];
    e.automation.insert("password".into(), Access::Shareable);
    e.automation.insert("otp".into(), Access::Shareable);
    assert_eq!(e.automation_access("otp"), Access::Private);
    let mut batch = refs.clone();
    batch.insert("SECOND".into(), "upass://1/username".into());
    assert!(resolve_for(&data, &batch, Access::Shareable).is_err());
    let e = &mut data.entries[0];
    e.custom = vec![
        CustomField {
            name: "same".into(),
            value: "fixture".into()
        };
        2
    ];
    e.automation.insert("custom/same".into(), Access::Shareable);
    assert_eq!(e.automation_access("custom/same"), Access::Private);
    e.trashed = true;
    assert!(resolve(&data, &refs).is_err());
    data.entries[0].trashed = false;
    data.entries[0].recategorize(Kind::Note);
    assert!(data.entries[0].automation.is_empty());
}
fn frame(s: &mut UnixStream) -> Result<Zeroizing<Vec<u8>>> {
    let mut n = [0; 4];
    s.read_exact(&mut n).map_err(|_| BAD)?;
    let n = u32::from_be_bytes(n) as usize;
    if n == 0 || n > LIMIT {
        return Err(BAD);
    }
    let mut bytes = Zeroizing::new(vec![0; n]);
    s.read_exact(&mut bytes).map_err(|_| BAD)?;
    Ok(bytes)
}
fn send(s: &mut UnixStream, bytes: &[u8]) -> Result<()> {
    if bytes.len() > LIMIT {
        return Err(BAD);
    }
    s.write_all(&(bytes.len() as u32).to_be_bytes())
        .and_then(|_| s.write_all(bytes))
        .map_err(|_| BAD)
}
fn peer_is(s: &UnixStream, expected: PathBuf) -> Result<()> {
    let path = ssh_socket::peer(s)
        .and_then(ssh_socket::process_path)
        .map_err(|_| IO)?;
    if path != expected.canonicalize().map_err(|_| IO)? {
        return Err(IO);
    }
    Ok(())
}
struct SocketFile(PathBuf);
impl Drop for SocketFile {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}
pub fn desktop(name: Option<&str>, program: &str, refs: &Fields) -> Result<Values> {
    serde_json::from_slice(&exchange(name, program, refs, None)?)
        .map(Zeroizing::new)
        .map_err(|_| BAD)
}
pub fn proxy_grant(
    name: Option<&str>,
    program: &str,
    reference: &str,
) -> Result<(u16, Zeroizing<String>)> {
    let project = std::env::current_dir().map_err(|_| BAD)?;
    let refs = Fields::from([("OPENAI_API_KEY".into(), reference.into())]);
    let (port, token): (u16, String) = serde_json::from_slice(&exchange(
        name,
        program,
        &refs,
        Some(project.to_str().ok_or(BAD)?),
    )?)
    .map_err(|_| BAD)?;
    Ok((port, Zeroizing::new(token)))
}
fn exchange(
    name: Option<&str>,
    program: &str,
    refs: &Fields,
    project: Option<&str>,
) -> Result<Zeroizing<Vec<u8>>> {
    let (l, path, _guard) = ssh_socket::bind_private("cli.sock", "cli.lock").map_err(|_| IO)?;
    let _cleanup = SocketFile(path);
    let exe = std::env::current_exe()
        .map_err(|_| IO)?
        .canonicalize()
        .map_err(|_| IO)?;
    let check: u32 = rand::random();
    eprintln!("Upass approval code: {check:08X}. Match it in the system prompt.");
    let app = exe.with_file_name("Upass.app").join("Contents/MacOS/Upass");
    eprintln!(
        "Upass: unlock the requested vault, then choose Tools → Authorize CLI Request… (工具 → 授权命令行请求…). Waiting 60s."
    );
    let start = Instant::now();
    loop {
        if start.elapsed() > Duration::from_secs(60) {
            return Err(BAD);
        }
        match l.accept() {
            Ok((mut s, _)) => {
                peer_is(&s, app)?;
                // Darwin can inherit O_NONBLOCK from the listener. Wait for the
                // approved frame (including delayed UI), not merely the first byte.
                s.set_nonblocking(false).map_err(|_| IO)?;
                s.set_read_timeout(Some(Duration::from_secs(65)))
                    .map_err(|_| IO)?;
                let fields = (name.unwrap_or(library::PERSONAL), program, refs, check);
                let msg = match project {
                    None => serde_json::to_vec(&fields),
                    Some(project) => serde_json::to_vec(&ProxyRequest {
                        project: project.into(),
                        grant: (fields.0.to_owned(), program.to_owned(), refs.clone(), check),
                    }),
                }
                .map_err(|_| BAD)?;
                send(&mut s, &msg)?;
                return frame(&mut s);
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(80))
            }
            Err(_) => return Err(IO),
        }
    }
}
type RequestFields = (String, String, Fields, u32);
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct ProxyRequest {
    project: String,
    grant: RequestFields,
}
fn request() -> Result<(UnixStream, String, String, Fields, u32, Option<String>)> {
    let home = std::env::var_os("HOME").ok_or(IO)?;
    let mut s =
        UnixStream::connect(PathBuf::from(home).join(".upass-ssh/cli.sock")).map_err(|_| IO)?;
    let exe = std::env::current_exe()
        .map_err(|_| IO)?
        .canonicalize()
        .map_err(|_| IO)?;
    peer_is(&s, exe.ancestors().nth(4).ok_or(IO)?.join("upass"))?;
    use std::os::fd::AsRawFd;
    if !unsafe { up_cli_verify_peer(s.as_raw_fd()) } {
        return Err(IO);
    }
    s.set_read_timeout(Some(Duration::from_secs(2)))
        .map_err(|_| IO)?;
    let bytes = frame(&mut s)?;
    let ((name, prog, refs, check), project) =
        if let Ok(p) = serde_json::from_slice::<ProxyRequest>(&bytes) {
            if !std::path::Path::new(&p.project).is_absolute()
                || p.grant.2.len() != 1
                || !p.grant.2.contains_key("OPENAI_API_KEY")
            {
                return Err(BAD);
            }
            (p.grant, Some(p.project))
        } else {
            (
                serde_json::from_slice::<RequestFields>(&bytes).map_err(|_| BAD)?,
                None,
            )
        };
    if refs.is_empty()
        || refs.len() > 8
        || std::iter::once(&prog)
            .chain(std::iter::once(&name))
            .chain(project.iter())
            .chain(refs.keys())
            .chain(refs.values())
            .any(|v| {
                v.len() > 256
                    || v.is_empty()
                    || v.chars()
                        .any(|c| !(c == ' ' || c.is_ascii_graphic() || c.is_alphanumeric()))
            })
    {
        return Err(BAD);
    }
    Ok((s, name, prog, refs, check, project))
}
pub(crate) fn authorize(st: Store) {
    let stamp = Ticket::capture(st);
    spawn(async move {
        let result = async {
            let (mut s, name, prog, refs, check, project) =
                blocking(request).await.map_err(|_| IO)??;
            let generation = crate::privacy::lock_generation();
            if !stamp.valid(st)
                || st.vault_name.get_untracked() != name
                || !st.read(|v| !v.is_demo())
            {
                return Err(BAD);
            }
            // Cap visible authorization scope; never put values in the OS prompt.
            let summary = refs
                .iter()
                .map(|(k, v)| format!("{k}={v}"))
                .collect::<Vec<_>>()
                .join(", ");
            let scope = project
                .as_ref()
                .map(|p| format!("OpenAI gpt-4.1-mini · 5 min · 8 calls\n{p}\n"))
                .unwrap_or_default();
            let reason = CString::new(format!(
                "Upass CLI {check:08X}: {scope}{prog}\n{name}: {summary}"
            ))
            .map_err(|_| BAD)?;
            if reason.as_bytes().len() > 480 {
                return Err("CLI approval is too long. Request fewer fields.");
            }
            let started = Instant::now();
            if !blocking(move || unsafe { up_cli_approve(reason.as_ptr()) })
                .await
                .unwrap_or(false)
                || started.elapsed() > Duration::from_secs(60)
                || !stamp.valid(st)
                || generation != crate::privacy::lock_generation()
            {
                return Err(BAD);
            }
            let purpose = if project.is_some() {
                Access::ProxyOnly
            } else {
                Access::Local
            };
            let fields = st
                .read(|v| Some(resolve_for(&v.data, &refs, purpose)))
                .ok_or(BAD)??;
            // No pending worker containing plaintext after re-lock. Fail on socket backpressure.
            s.set_nonblocking(true).map_err(|_| BAD)?;
            if project.is_some() {
                let (grant, port, token) = proxy::start(&fields[0].1, generation)?;
                let reply =
                    Zeroizing::new(serde_json::to_vec(&(port, token.as_str())).map_err(|_| BAD)?);
                send(&mut s, &reply)?;
                st.proxy.set(Some(std::rc::Rc::new(grant)));
                Ok(())
            } else {
                send(
                    &mut s,
                    &Zeroizing::new(serde_json::to_vec(&*fields).map_err(|_| BAD)?),
                )
            }
        }
        .await;
        if let Err(e) = result
            && stamp.valid(st)
        {
            st.say(e)
        }
    });
}
