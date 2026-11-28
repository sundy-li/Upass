//! Ask the system client for the effective configuration; never pass the alias
//! or its config back to the password-bearing child. Only a direct, pinned
//! connection to the approved (user, hostname, port) may receive a password.
use super::{SSH, Target};
use std::{
    collections::BTreeMap,
    path::Path,
    process::{Command, Stdio},
};

type Config = BTreeMap<String, Vec<String>>;

fn dump(alias: &str, config: Option<&Path>) -> Option<Config> {
    let mut cmd = Command::new(SSH);
    cmd.arg("-G");
    if let Some(path) = config {
        cmd.arg("-F").arg(path);
    }
    let output = cmd
        .args(["--", alias])
        .env("LC_ALL", "C")
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let mut fields = Config::new();
    for line in std::str::from_utf8(&output.stdout).ok()?.lines() {
        let (name, value) = line.split_once(' ')?;
        fields
            .entry(name.to_ascii_lowercase())
            .or_default()
            .push(value.to_owned());
    }
    Some(fields)
}

pub(super) fn resolve(destination: &str, config: Option<&Path>) -> Option<(Target, bool)> {
    let (explicit_user, alias) = match destination.split_once('@') {
        Some((user, host)) => {
            Target::new(user, "localhost", 22)?;
            (true, host)
        }
        None => (false, destination),
    };
    if alias.is_empty()
        || alias.len() > 253
        || alias.starts_with('-')
        || !alias
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
    {
        return None;
    }
    let mut effective = dump(destination, config)?;
    let mut defaults = dump(destination, Some(Path::new("/dev/null")))?;
    fn take(cfg: &mut Config, name: &str) -> Option<String> {
        let values = cfg.remove(name)?;
        if values.len() != 1 {
            return None;
        }
        values.into_iter().next()
    }
    let user = take(&mut effective, "user")?;
    let host = take(&mut effective, "hostname")?;
    let port = take(&mut effective, "port")?.parse().ok()?;
    // Don't treat every bare hostname as an alias. Require a real HostName mapping.
    if !explicit_user && host.eq_ignore_ascii_case(alias) {
        return None;
    }
    for name in ["user", "hostname", "port"] {
        defaults.remove(name);
    }
    let compression = match take(&mut effective, "compression")?.as_str() {
        "yes" => true,
        "no" => false,
        _ => return None,
    };
    defaults.remove("compression");
    // Keys/agent settings aren't involved in a password-only grant. SendEnv
    // is deliberately not forwarded. For any other non-default behavior
    // (e.g. jumping, host-key alias, remote command, forwarding, BatchMode),
    // preserve ordinary ssh semantics rather than guessing or bypassing it.
    for name in [
        "identityfile",
        "identityagent",
        "identitiesonly",
        "addkeystoagent",
        "usekeychain",
        "sendenv",
        "pubkeyauthentication",
    ] {
        effective.remove(name);
        defaults.remove(name);
    }
    if effective
        .get("stricthostkeychecking")
        .is_some_and(|v| v == &["true"] || v == &["yes"])
    {
        effective.remove("stricthostkeychecking");
        defaults.remove("stricthostkeychecking");
    }
    if let Some(name) = effective
        .keys()
        .chain(defaults.keys())
        .find(|k| effective.get(*k) != defaults.get(*k))
    {
        eprintln!("Upass：此别名使用非默认 SSH 设置（{name}），已交还系统 ssh，不提供密码。");
        return None;
    }
    Some((Target::new(&user, &host, port)?, compression))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn evaluate_alias_without_flattening_routes_or_auth_policy() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config");
        for extra in [
            "",
            "IdentityFile ~/.ssh/fixture",
            "Compression yes",
            "StrictHostKeyChecking yes",
            "ProxyJump qa@jump.test",
            "HostKeyAlias different",
            "BatchMode yes",
            "PasswordAuthentication no",
            "LocalForward 4001 localhost:4000",
        ] {
            std::fs::write(&path,format!("Host arch1\n HostName 127.0.0.1\n User qa\n Port 2222\n {extra}\nHost *\n User ignored\n")).unwrap();
            let expect = extra.is_empty()
                || extra == "Compression yes"
                || extra.starts_with("IdentityFile")
                || extra.starts_with("StrictHostKeyChecking");
            assert_eq!(
                resolve("arch1", Some(&path)),
                if expect {
                    Target::new("qa", "127.0.0.1", 2222).map(|t| (t, extra == "Compression yes"))
                } else {
                    None
                },
                "{extra}"
            );
        }
        assert!(resolve("qa@arch1", Some(&path)).is_none()); // forwarding stays excluded
        std::fs::write(
            &path,
            "Host arch1\n HostName 127.0.0.1\n User other\n Compression yes\n",
        )
        .unwrap();
        assert_eq!(
            resolve("qa@arch1", Some(&path)),
            Some((Target::new("qa", "127.0.0.1", 22).unwrap(), true))
        );
        assert!(resolve("other", Some(&path)).is_none());
        assert!(resolve("-V", Some(&path)).is_none());
    }
}
