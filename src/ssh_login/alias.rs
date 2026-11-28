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

/// Transfer only known transport options with validated scalar values. Never
/// forward arbitrary ssh -G fields (they may change routing, trust or run commands).
#[derive(Default, Debug, PartialEq, Eq)]
pub(super) struct Transport(Vec<String>);
impl Transport {
    fn extract(effective: &mut Config, defaults: &mut Config) -> Option<Self> {
        let mut options = Vec::new();
        for (key, boolean) in [
            ("compression", true),
            ("connecttimeout", false),
            ("serveraliveinterval", false),
            ("serveralivecountmax", false),
            ("tcpkeepalive", true),
            ("connectionattempts", false),
        ] {
            let actual = effective.remove(key);
            if actual == defaults.remove(key) {
                continue;
            }
            let values = actual?;
            let [value] = values.as_slice() else {
                return None;
            };
            let value = if boolean {
                match value.as_str() {
                    "yes" | "no" => value.clone(),
                    _ => return None,
                }
            } else {
                value.parse::<u32>().ok()?.to_string()
            };
            options.push(format!("{key}={value}"));
        }
        Some(Self(options))
    }
    pub(super) fn apply(&self, cmd: &mut Command) {
        for option in &self.0 {
            cmd.arg("-o").arg(option);
        }
        if !self.0.iter().any(|o| o.starts_with("connecttimeout=")) {
            cmd.args(["-o", "ConnectTimeout=15"]);
        }
    }
}

pub(super) fn resolve(destination: &str, config: Option<&Path>) -> Option<(Target, Transport)> {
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
    let transport = Transport::extract(&mut effective, &mut defaults)?;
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
    // These two settings are owned by protected(), not by the alias. Never
    // copy their values (ForwardAgent can also be a socket path).
    for enforced in ["stricthostkeychecking", "forwardagent"] {
        effective.remove(enforced);
        defaults.remove(enforced);
    }
    let unsupported: std::collections::BTreeSet<_> = effective
        .keys()
        .chain(defaults.keys())
        .filter(|k| effective.get(*k) != defaults.get(*k))
        .map(String::as_str)
        .collect();
    if !unsupported.is_empty() {
        let names = unsupported.into_iter().collect::<Vec<_>>().join(", ");
        eprintln!("Upass：此别名使用不支持的 SSH 设置（{names}），已交还系统 ssh，不提供密码。");
        return None;
    }
    Some((Target::new(&user, &host, port)?, transport))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn aliases_cannot_relax_the_password_clients_security_settings() {
        let dir = tempfile::tempdir().unwrap();
        let cfg = dir.path().join("config");
        for (checking, agent) in [
            ("no", "yes"),
            ("accept-new", "/tmp/fixture-agent"),
            ("ask", "no"),
        ] {
            std::fs::write(&cfg,format!("Host arch1\n HostName 127.0.0.1\n User qa\n StrictHostKeyChecking {checking}\n ForwardAgent {agent}\n")).unwrap();
            let (target, transport) = resolve("arch1", Some(&cfg)).unwrap();
            let protected =
                super::super::protected(&target, "/tmp/fixture-known-hosts", &transport);
            let output = Command::new(SSH)
                .arg("-G")
                .args(protected.get_args())
                .output()
                .unwrap();
            assert!(output.status.success());
            let config = String::from_utf8(output.stdout).unwrap();
            assert!(config.lines().any(|l| matches!(
                l,
                "stricthostkeychecking true" | "stricthostkeychecking yes"
            )));
            assert!(config.lines().any(|l| l == "forwardagent no"));
        }
    }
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
                    Target::new("qa", "127.0.0.1", 2222).map(|t| {
                        (
                            t,
                            if extra == "Compression yes" {
                                Transport(vec!["compression=yes".into()])
                            } else {
                                Transport::default()
                            },
                        )
                    })
                } else {
                    None
                },
                "{extra}"
            );
        }
        assert!(resolve("qa@arch1", Some(&path)).is_none()); // forwarding stays excluded
        std::fs::write(
            &path,
            "Host arch1\n HostName 127.0.0.1\n User other\n Compression yes\n ConnectTimeout 45\n ServerAliveInterval 30\n ServerAliveCountMax 5\n TCPKeepAlive no\n ConnectionAttempts 2\n",
        )
        .unwrap();
        assert_eq!(
            resolve("qa@arch1", Some(&path)),
            Some((
                Target::new("qa", "127.0.0.1", 22).unwrap(),
                Transport(
                    [
                        "compression=yes",
                        "connecttimeout=45",
                        "serveraliveinterval=30",
                        "serveralivecountmax=5",
                        "tcpkeepalive=no",
                        "connectionattempts=2"
                    ]
                    .map(String::from)
                    .to_vec()
                )
            ))
        );
        assert!(resolve("other", Some(&path)).is_none());
        assert!(resolve("-V", Some(&path)).is_none());
    }
}
