//! SSH destinations, public keys and the opt-in password-login entry point.
use crate::{
    model::{Attachment, Entry, Kind, Result},
    state::Store,
    transfer::{edit_item, pick, safe_name},
    ui::*,
};
use data_encoding::{BASE64, BASE64_NOPAD};
use nsh_core::{
    file_dialog::{FileFilter, OpenDialog},
    prelude::*,
};
use sha2::{Digest, Sha256};
use std::{fs::File, io::Read, net::Ipv6Addr, path::Path};
use zeroize::Zeroizing;
#[cfg(target_os = "macos")]
pub(crate) mod private_key;
const BAD_HOST: &str = "请填写有效的 SSH 主机地址（主机名、IP 或 主机:端口）和用户名。";
const BAD_KEY: &str = "仅支持单行 OpenSSH Ed25519 公钥，不接受私钥、证书或 authorized_keys 选项。";
const LIMIT: usize = 4096;
pub(super) fn command(host: &str, user: &str) -> Result<String> {
    let host = host.trim();
    let user = user.trim();
    if user.len() > 64
        || user.starts_with('-')
        || !user
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c))
    {
        return Err(BAD_HOST);
    }
    let (name, port) = if let Some(rest) = host.strip_prefix('[') {
        let (ip, end) = rest.split_once(']').ok_or(BAD_HOST)?;
        ip.parse::<Ipv6Addr>().map_err(|_| BAD_HOST)?;
        (
            ip,
            if end.is_empty() {
                None
            } else {
                Some(end.strip_prefix(':').ok_or(BAD_HOST)?)
            },
        )
    } else if host.parse::<Ipv6Addr>().is_ok() {
        (host, None)
    } else {
        let (name, p) = host
            .split_once(':')
            .map_or((host, None), |(a, b)| (a, Some(b)));
        if name.len() > 253
            || !name.split('.').all(|l| {
                !l.is_empty()
                    && l.len() <= 63
                    && !l.starts_with('-')
                    && !l.ends_with('-')
                    && l.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-')
            })
        {
            return Err(BAD_HOST);
        }
        (name, p)
    };
    let mut cmd = String::from("ssh");
    if let Some(p) = port {
        let n = p
            .parse::<u16>()
            .ok()
            .filter(|n| *n != 0 && p.bytes().all(|c| c.is_ascii_digit()))
            .ok_or(BAD_HOST)?;
        cmd.push_str(&format!(" -p {n}"));
    }
    if !user.is_empty() {
        cmd.push_str(&format!(" -l {user}"));
    }
    Ok(format!("{cmd} -- {name}"))
}
struct PublicKey {
    line: String,
    fingerprint: String,
}
fn public_key(bytes: &[u8]) -> Result<PublicKey> {
    if bytes.len() > LIMIT {
        return Err(BAD_KEY);
    }
    let text = std::str::from_utf8(bytes).map_err(|_| BAD_KEY)?;
    let text = text
        .strip_suffix("\r\n")
        .or_else(|| text.strip_suffix('\n'))
        .unwrap_or(text);
    if text.chars().any(|c| c.is_control() && c != '\t') {
        return Err(BAD_KEY);
    }
    let mut fields = text.split_ascii_whitespace();
    if fields.next() != Some("ssh-ed25519") {
        return Err(BAD_KEY);
    }
    let b64 = fields.next().ok_or(BAD_KEY)?;
    let blob = BASE64.decode(b64.as_bytes()).map_err(|_| BAD_KEY)?;
    // RFC 8709: exactly two SSH strings, the 11-byte type and the 32-byte public key.
    if blob.len() != 51 || !blob.starts_with(b"\0\0\0\x0bssh-ed25519\0\0\0\x20") {
        return Err(BAD_KEY);
    }
    Ok(PublicKey {
        line: format!("ssh-ed25519 {b64}"),
        fingerprint: format!("SHA256:{}", BASE64_NOPAD.encode(&Sha256::digest(&blob))),
    })
}
fn public_line(line: &str, email: &str) -> String {
    match crate::preferences::ssh_email(email) {
        Some(s) if !s.is_empty() => format!("{line} {s}"),
        _ => line.to_owned(),
    }
}
fn configured_line(st: Store, line: &str) -> String {
    st.prefs
        .with_untracked(|p| public_line(line, &p.ssh_public_email))
}
fn key_attachment(a: &Attachment) -> Option<PublicKey> {
    if !a.name.ends_with(".pub") || a.encoded.len() > LIMIT * 2 {
        return None;
    }
    let bytes = Zeroizing::new(BASE64.decode(a.encoded.as_bytes()).ok()?);
    public_key(&bytes).ok()
}
fn import(e: &mut Entry, path: &Path) -> Result<()> {
    if !e.active() || e.kind != Kind::Server {
        return Err("请先恢复条目。");
    }
    let name = path
        .file_name()
        .and_then(|s| s.to_str())
        .filter(|n| safe_name(n) && n.ends_with(".pub"))
        .ok_or(BAD_KEY)?;
    if !path
        .symlink_metadata()
        .is_ok_and(|m| m.is_file() && m.len() <= LIMIT as u64)
    {
        return Err(BAD_KEY);
    }
    let f = File::open(path).map_err(|_| BAD_KEY)?;
    let mut bytes = Zeroizing::new(vec![]);
    f.take((LIMIT + 1) as u64)
        .read_to_end(&mut bytes)
        .map_err(|_| BAD_KEY)?;
    let key = public_key(&bytes)?;
    if e.attachments
        .iter()
        .filter_map(key_attachment)
        .any(|k| k.fingerprint == key.fingerprint)
    {
        return Err("此公钥已存在。");
    }
    if e.attachments.iter().any(|a| a.name == name) {
        return Err("已有同名附件，请先重命名文件。");
    }
    if e.attachments.len() >= 4 {
        return Err("每个条目最多 4 个附件。");
    }
    e.attachments.push(Attachment {
        name: name.into(),
        encoded: BASE64.encode(&bytes),
    });
    Ok(())
}
pub fn tools(st: Store, e: &Entry) -> View {
    let id = e.id;
    let mut area = card().child(title("SSH 登录", 17.));
    match command(&e.extra, &e.account) {
        Ok(cmd) => {
            area = area.child(label(cmd.clone(), 13., INK)).child(action(
                "复制 SSH 命令",
                false,
                move || st.copy(&cmd),
            ));
        }
        Err(_) => area = area.child(label(BAD_HOST, 13., MUTED)),
    };
    #[cfg(target_os = "macos")]
    if let Some(target) = crate::ssh_login::Target::entry(e) {
        area = area
            .child(label(
                "接入终端后直接输入 ssh 别名，在请求页允许密码登录，可记住到锁库、仅一次或自定义小时。",
                13.,
                MUTED,
            ))
            .child(label(target.example(), 13., INK))
            .child(
                row()
                    .flex_wrap()
                    .child(action("复制终端接入命令", false, move || {
                        if let Some(c) = crate::ssh_login::setup_command() {
                            st.copy(&c);
                        }
                    }))
                    .child(dynamic(move || {
                        let active = st
                            .ssh_grant
                            .with(|g| g.as_ref().is_some_and(|g| g.id == id));
                        action(
                            if active {
                                "撤销 SSH 授权"
                            } else {
                                "授权一次 SSH 密码登录"
                            },
                            !active,
                            move || {
                                st.ssh_grant.set(None);
                                if active {
                                    return;
                                }
                                if crate::privacy::expired() {
                                    st.lock();
                                    return;
                                }
                                if let Some(e) = st.entry(id) {
                                    match crate::ssh_login::Grant::arm(st, &e) {
                                        Ok(g) => {
                                            st.ssh_grant.set(Some(std::rc::Rc::new(g)));
                                            st.say("SSH 已授权一次，请在两分钟内登录。");
                                        }
                                        Err(_) => st.say(
                                            "无法授权。请检查条目是否唯一、本机连接目录是否可用。",
                                        ),
                                    }
                                }
                            },
                        )
                    })),
            );
    } else {
        area = area.child(label(
            "自动登录需要明确的用户名、有效主机和单行密码。",
            13.,
            MUTED,
        ));
    }
    #[cfg(target_os = "macos")]
    if st.read(|s| !s.is_demo()) {
        if e.agent_key.is_some() || !e.account.is_empty() {
            area = area.child(agent_tools(st, e));
        }
    }
    for a in &e.attachments {
        if let Some(k) = key_attachment(a) {
            area = area
                .child(label(a.name.clone(), 13., INK))
                .child(label(k.fingerprint, 13., MUTED))
                .child(action("复制 SSH 公钥", false, move || {
                    st.copy(&configured_line(st, &k.line))
                }));
        }
    }
    area.child(action("导入 Ed25519 公钥", false, move || {
        pick(
            st,
            OpenDialog::files().filter(FileFilter::new("OpenSSH public key", ["pub"])),
            move |p| {
                if edit_item(st, id, |e| import(e, &p)) {
                    st.say("SSH 公钥已保存。");
                }
            },
        )
    }))
}
#[cfg(target_os = "macos")]
pub fn agent_tools(st: Store, e: &Entry) -> View {
    use crate::transfer::{Ticket, save};
    let id = e.id;
    let area = card().child(title("SSH 密钥", 17.));
    if !e.active() || st.read(|s| s.is_demo()) {
        return area.child(label("请在已解锁的真实库中管理密钥。", 13., MUTED));
    }
    if let Some(k) = &e.agent_key {
        let line = crate::key_agent::public(&k.public);
        let copy = line.clone();
        let exporting = signal(false);
        return area
            .child(label(
                public_key(line.as_bytes())
                    .expect("generated Ed25519 public key")
                    .fingerprint,
                13.,
                MUTED,
            ))
            .child(action("复制 Agent 登录公钥", false, move || {
                st.copy(&configured_line(st, &copy))
            }))
            .child(action("另存公钥（.pub）", false, move || {
                let text = format!("{}\n", configured_line(st, &line));
                save(st, "upass-ed25519.pub".into(), move |p| {
                    use std::io::Write;
                    let result = std::fs::OpenOptions::new()
                        .write(true)
                        .create_new(true)
                        .open(p)
                        .and_then(|mut f| f.write_all(text.as_bytes()));
                    st.say(if result.is_ok() {
                        "公钥已保存。"
                    } else {
                        "未保存，请选择新的文件名。"
                    });
                });
            }))
            .child(when(
                move || !exporting.get(),
                move || action("导出加密私钥", false, move || exporting.set(true)),
            ))
            .child(when(
                move || exporting.get(),
                move || key_export_form(st, id, exporting),
            ));
    }
    let phrase = signal(String::new());
    area.child(action(
        "生成 Agent 登录密钥（Ed25519）",
        false,
        move || {
            if st.change(|s| s.generate_agent_key(id)) {
                st.say("密钥已保存。");
            }
        },
    ))
    .child(named(
        "私钥文件口令（未加密则留空）",
        field("文件口令", phrase, true),
    ))
    .child(action("导入 OpenSSH Ed25519 私钥", false, move || {
        let password = Zeroizing::new(phrase.get_untracked());
        phrase.set(String::new());
        pick(st, OpenDialog::files(), move |path| {
            let stamp = Ticket::capture(st);
            spawn(async move {
                let result = blocking(move || private_key::read_seed(&path, &password)).await;
                if !stamp.valid(st) {
                    return;
                }
                match result {
                    Ok(Ok(seed)) => {
                        if st.change(|s| s.store_agent_seed(id, &seed)) {
                            st.say("私钥已加密保存。原文件未删除。");
                        }
                    }
                    Ok(Err(m)) => st.say(m),
                    Err(_) => st.say("读取密钥失败。"),
                }
            });
        });
    }))
}
#[cfg(target_os = "macos")]
fn key_export_form(st: Store, id: u64, show: Signal<bool>) -> View {
    let master = signal(String::new());
    let phrase = signal(String::new());
    let again = signal(String::new());
    let clear = move || {
        master.set(String::new());
        phrase.set(String::new());
        again.set(String::new());
    };
    view()
        .gap_2()
        .child(label(
            "导出的副本可脱离 Upass 使用，锁库不会撤销它。请妥善保管文件和口令。",
            13.,
            ALERT,
        ))
        .child(named("Upass 主密码", field("输入主密码", master, true)))
        .child(named("新文件口令", field("至少 12 个字符", phrase, true)))
        .child(named(
            "确认文件口令",
            field("再次输入文件口令", again, true),
        ))
        .child(
            row()
                .child(action("取消", false, move || {
                    clear();
                    show.set(false)
                }))
                .child(action("验证并选择保存位置", true, move || {
                    let m = Zeroizing::new(master.get_untracked());
                    let p = Zeroizing::new(phrase.get_untracked());
                    let c = Zeroizing::new(again.get_untracked());
                    clear();
                    let ticket = crate::transfer::Ticket::capture(st);
                    if !ticket.valid(st) {
                        return;
                    }
                    let pem = match st.read(|s| Some(s.encrypted_agent_key(id, &m, &p, &c))) {
                        Some(Ok(key)) => key,
                        Some(Err(e)) => {
                            st.say(e);
                            return;
                        }
                        None => return,
                    };
                    if !ticket.valid(st) {
                        return;
                    }
                    show.set(false);
                    crate::transfer::save(st, "upass-ed25519".into(), move |path| {
                        match crate::vault::write(&path, pem.as_bytes(), true) {
                            Ok(()) => st.say("加密私钥已导出。"),
                            Err(e) => st.say(e),
                        }
                    });
                })),
        )
}
#[cfg(target_os = "macos")]
pub fn agent_prompt(st: Store, p: std::rc::Rc<crate::key_agent::Prompt>) -> View {
    let pass = signal(String::new());
    let yes = p.clone();
    use crate::ssh_login::approval::Choice;
    let mode = signal(0u8);
    let hours = signal("1".to_owned());
    let error = signal(String::new());
    let deny = p.clone();
    card()
        .child(title("允许 SSH 使用这把密钥签名？", 20.))
        .child(label(p.title.clone(), 16., INK))
        .child(label(p.detail(), 14., MUTED))
        .child(label(
            "核对服务器主机指纹。输入库主密码；若本库已启用 Touch ID，可留空并使用系统验证。",
            14.,
            MUTED,
        ))
        .child(
            row().flex_wrap().children(
                ["记住到锁库", "仅一次", "自定义小时"]
                    .into_iter()
                    .enumerate()
                    .map(|(i, t)| {
                        action(
                            move || {
                                format!(
                                    "{} {}",
                                    if mode.get() == i as u8 { "●" } else { "○" },
                                    tr(t)
                                )
                            },
                            false,
                            move || mode.set(i as u8),
                        )
                    }),
            ),
        )
        .child(when(
            move || mode.get() == 2,
            move || named("小时（1–168）", field("小时", hours, false)),
        ))
        .child(label(move || error.get(), 13., ALERT))
        .child(named("SSH 签名授权主密码", field("主密码", pass, true)))
        .child(
            row()
                .flex_wrap()
                .child(action("拒绝签名", false, move || {
                    pass.set(String::new());
                    crate::key_agent::deny(st, &deny)
                }))
                .child(action("允许签名", true, move || {
                    let choice = match mode.get_untracked() {
                        0 => Choice::Lock,
                        1 => Choice::Once,
                        _ => match hours.get_untracked().trim().parse::<u16>() {
                            Ok(n @ 1..=168) => Choice::Hours(n),
                            _ => {
                                error.set("请输入 1–168 之间的整数小时。".into());
                                return;
                            }
                        },
                    };
                    let v = Zeroizing::new(pass.get_untracked());
                    pass.set(String::new());
                    crate::key_agent::approve(st, &yes, &v, choice)
                })),
        )
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn global_email_only_changes_comment() {
        let line =
            "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA";
        let tagged = public_line(line, " test+key@example.com ");
        assert_eq!(tagged, format!("{line} test+key@example.com"));
        assert_eq!(
            public_key(tagged.as_bytes()).unwrap().fingerprint,
            public_key(line.as_bytes()).unwrap().fingerprint
        );
        for invalid in ["", "a@a.com\nssh-key", "x y@example.com", "a@@foo", "no-at"] {
            assert_eq!(public_line(line, invalid), line);
        }
    }
    #[test]
    fn ssh_destinations_are_data_not_shell_fragments() {
        assert_eq!(
            command("[::1]:2222", "unit").unwrap(),
            "ssh -p 2222 -l unit -- ::1"
        );
        assert_eq!(command("dev.example", "").unwrap(), "ssh -- dev.example");
        for bad in [
            "-F",
            "host;id",
            "x\ny",
            "x:0",
            "x:65536",
            "host:2;id",
            "$(date)",
            "ssh://host",
        ] {
            assert!(command(bad, "unit").is_err());
        }
        assert!(command("localhost", "a b").is_err());
    }
    #[test]
    fn import_validates_deduplicates_and_matches_openssh_fingerprint() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("qa.pub");
        let mut blob = b"\0\0\0\x0bssh-ed25519\0\0\0\x20".to_vec();
        blob.extend(0..32);
        let line = format!("ssh-ed25519 {} test fixture\n", BASE64.encode(&blob));
        std::fs::write(&path, &line).unwrap();
        let mut e = Entry::blank(Kind::Server);
        import(&mut e, &path).unwrap();
        assert!(import(&mut e, &path).is_err());
        let key = key_attachment(&e.attachments[0]).unwrap();
        let info = std::process::Command::new("/usr/bin/ssh-keygen")
            .args(["-E", "sha256", "-lf"])
            .arg(&path)
            .output()
            .unwrap();
        assert!(info.status.success());
        assert!(
            String::from_utf8(info.stdout)
                .unwrap()
                .contains(&key.fingerprint)
        );
        assert!(!key.line.contains("fixture"));
        for input in [
            "-----BEGIN OPENSSH PRIVATE KEY-----",
            "ssh-ed25519 YQ==",
            &format!("{line}{line}"),
            &format!("command=foo {line}"),
        ] {
            assert!(public_key(input.as_bytes()).is_err());
        }
        e.archived = true;
        assert!(import(&mut e, &path).is_err());
    }
}
