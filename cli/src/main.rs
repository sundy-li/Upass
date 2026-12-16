use clap::{ArgGroup, Args, CommandFactory, Parser, Subcommand};
use std::{
    collections::BTreeMap,
    env,
    path::{Path, PathBuf},
    process::Command,
};
use zeroize::Zeroizing;
mod project;
mod service;
type Result<T> = std::result::Result<T, &'static str>;
type Fields = BTreeMap<String, String>;
type Values = Zeroizing<Vec<(String, String)>>;

#[derive(Parser)]
#[command(
    name = "upass",
    version,
    propagate_version = true,
    about = "Upass CLI — local vaults and encrypted sync"
)]
struct Cli {
    #[command(subcommand)]
    command: Option<Action>,
}
#[derive(Subcommand)]
enum Action {
    /// Start sync on 127.0.0.1:18765 or manage UPASS_DB. Use --provision for a new slot.
    Server(Box<upass_server::Args>),
    /// Scan a project for configuration and secret references.
    #[command(visible_alias = "status")]
    Scan {
        #[arg(default_value = ".")]
        project_dir: PathBuf,
    },
    /// Resolve vault references for a trusted program, without shell interpolation.
    Run(RunArgs),
    #[cfg(target_os = "macos")]
    /// Generate a one-time device invitation.
    Pair {
        #[arg(long)]
        vault: Option<String>,
        #[arg(long,default_value="reader",value_parser=["reader","editor"])]
        role: String,
    },
    #[cfg(target_os = "macos")]
    /// List vault entries.
    List {
        #[arg(long)]
        vault: Option<String>,
    },
    #[cfg(target_os = "macos")]
    /// Check against an offline password corpus.
    Audit {
        #[arg(long)]
        vault: Option<String>,
        #[arg(long, value_name = "CORPUS")]
        pwned: String,
    },
    #[cfg(target_os = "macos")]
    /// Preview migration of dotenv values; write only with --apply.
    Migrate {
        env_file: PathBuf,
        #[arg(long)]
        vault: Option<String>,
        #[arg(long)]
        apply: bool,
    },
    #[cfg(target_os = "macos")]
    /// Issue or check a scoped service grant.
    #[command(subcommand)]
    Service(ServiceAction),
    #[cfg(target_os = "macos")]
    /// Run a program with a limited local API proxy.
    #[command(subcommand)]
    Proxy(ProxyAction),
}
#[cfg(target_os = "macos")]
#[derive(Subcommand)]
enum ServiceAction {
    /// Compare a receipt with the current vault.
    Check {
        receipt: String,
        #[arg(long)]
        vault: Option<String>,
    },
    /// Create a sealed grant and a separate token file.
    Issue {
        https_url: String,
        grant_file: String,
        token_file: String,
        #[arg(long)]
        receipt: Option<String>,
        #[arg(long)]
        vault: Option<String>,
        #[arg(long, required = true, value_name = "NAME=upass://ID/FIELD")]
        env: Vec<String>,
    },
}
#[cfg(target_os = "macos")]
#[derive(Subcommand)]
enum ProxyAction {
    /// Request a temporary OpenAI proxy grant.
    Openai {
        #[arg(long)]
        vault: Option<String>,
        #[arg(long, value_name = "upass://ID/custom/FIELD")]
        key: String,
        #[arg(last = true, required = true, value_name = "PROGRAM_AND_ARGS")]
        argv: Vec<String>,
    },
}
#[derive(Args)]
#[command(group=ArgGroup::new("mode").args(["desktop","standalone","service"]),group=ArgGroup::new("source").args(["env","env_file"]).required(true))]
struct RunArgs {
    /// Ask the desktop app for approval (default on macOS).
    #[arg(long)]
    desktop: bool,
    /// Unlock in the terminal (macOS).
    #[arg(long)]
    standalone: bool,
    /// Use UPASS_SERVICE_ACCOUNT_TOKEN.
    #[arg(long, conflicts_with = "vault")]
    service: bool,
    #[arg(long)]
    vault: Option<String>,
    /// Repeat for up to eight bindings: username, password or custom/LABEL.
    #[arg(long, value_name = "NAME=upass://ID/FIELD")]
    env: Vec<String>,
    #[arg(long)]
    env_file: Option<PathBuf>,
    /// Absolute program path followed by its arguments.
    #[arg(last = true, required = true, value_name = "PROGRAM_AND_ARGS")]
    argv: Vec<String>,
}
fn valid_name(name: &str) -> bool {
    name.len() <= 80
        && name.starts_with(|c: char| c.is_ascii_uppercase())
        && name
            .bytes()
            .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == b'_')
        && !name.starts_with("UPASS_")
}
fn bindings(entries: &[String]) -> Result<Fields> {
    if !(1..=8).contains(&entries.len()) {
        return Err("Expected one to eight bindings.");
    }
    let mut fields = Fields::new();
    for entry in entries {
        let (name, r) = entry
            .split_once('=')
            .ok_or("Expected NAME=upass://ID/FIELD.")?;
        if !valid_name(name)
            || !r.starts_with("upass://")
            || r.len() > 512
            || r.chars().any(char::is_control)
            || fields.insert(name.into(), r.into()).is_some()
        {
            return Err("Invalid or duplicate binding.");
        }
    }
    Ok(fields)
}
fn program(argv: &[String]) -> Result<&str> {
    argv.first()
        .filter(|s| Path::new(s).is_absolute())
        .map(String::as_str)
        .ok_or("Use an absolute executable path, not a shell fragment.")
}
fn run(action: Action) -> Result<i32> {
    #[cfg(target_os = "macos")]
    use nsh_app_upass::cli_access;
    match action {
        Action::Server(args) => {
            if let Err(e) = upass_server::run(*args) {
                eprintln!("upass server: {e}");
                return Ok(1);
            }
        }
        Action::Scan { project_dir } => println!(
            "{}",
            serde_json::to_string_pretty(&project::scan(&project_dir)?)
                .map_err(|_| "Encoding error")?
        ),
        Action::Run(args) => return execute(args),
        #[cfg(target_os = "macos")]
        Action::Pair { vault, role } => cli_access::pair(vault.as_deref(), &role)?,
        #[cfg(target_os = "macos")]
        Action::List { vault } => println!(
            "{}",
            serde_json::to_string(&cli_access::list(vault.as_deref())?)
                .map_err(|_| "Encoding error")?
        ),
        #[cfg(target_os = "macos")]
        Action::Audit { vault, pwned } => println!(
            "{}",
            serde_json::to_string(&cli_access::audit(vault.as_deref(), &pwned)?)
                .map_err(|_| "Encoding error")?
        ),
        #[cfg(target_os = "macos")]
        Action::Migrate {
            env_file,
            vault,
            apply,
        } => project::migrate(&env_file, vault.as_deref(), apply)?,
        #[cfg(target_os = "macos")]
        Action::Service(ServiceAction::Check { receipt, vault }) => {
            return service::check(&receipt, vault.as_deref());
        }
        #[cfg(target_os = "macos")]
        Action::Service(ServiceAction::Issue {
            https_url,
            grant_file,
            token_file,
            receipt,
            vault,
            env,
        }) => service::issue(
            &https_url,
            &grant_file,
            &token_file,
            receipt.as_deref(),
            vault.as_deref(),
            &bindings(&env)?,
        )?,
        #[cfg(target_os = "macos")]
        Action::Proxy(ProxyAction::Openai { vault, key, argv }) => {
            use std::os::unix::process::CommandExt;
            let prog = program(&argv)?;
            if !key.starts_with("upass://") {
                return Err("Expected a vault reference.");
            }
            let (port, token) = cli_access::proxy_grant(vault.as_deref(), prog, &key)?;
            let mut child = Command::new(prog);
            child.env_clear();
            for k in ["PATH", "HOME", "TMPDIR", "LANG", "TERM"] {
                if let Some(v) = env::var_os(k) {
                    child.env(k, v);
                }
            }
            child
                .env("OPENAI_BASE_URL", format!("http://127.0.0.1:{port}/v1"))
                .env("OPENAI_API_KEY", token.as_str())
                .args(&argv[1..]);
            drop(token);
            let _ = child.exec();
            return Err("Could not start command. Revoke the proxy grant in Upass.");
        }
    }
    Ok(0)
}
fn execute(args: RunArgs) -> Result<i32> {
    let prog = program(&args.argv)?;
    let refs = match args.env_file {
        Some(path) => project::bindings(&path)?,
        None => bindings(&args.env)?,
    };
    if refs.is_empty() {
        return Err("No bindings.");
    }
    let values = if args.service {
        service::fetch(
            &Zeroizing::new(
                env::var("UPASS_SERVICE_ACCOUNT_TOKEN")
                    .map_err(|_| "Missing UPASS_SERVICE_ACCOUNT_TOKEN.")?,
            ),
            &refs,
        )?
    } else {
        #[cfg(target_os = "macos")]
        if args.standalone {
            nsh_app_upass::cli_access::standalone(args.vault.as_deref(), &refs)?
        } else {
            nsh_app_upass::cli_access::desktop(args.vault.as_deref(), prog, &refs)?
        }
        #[cfg(not(target_os = "macos"))]
        return Err("Unsupported mode on this platform.");
    };
    if values.len() != refs.len()
        || refs
            .keys()
            .any(|k| !values.iter().any(|(name, _)| name == k))
    {
        return Err("Incomplete response. No command started.");
    }
    let mut child = Command::new(prog);
    child
        .args(&args.argv[1..])
        .env_remove("UPASS_SERVICE_ACCOUNT_TOKEN")
        .env_remove("UPASS_GITHUB_OIDC")
        .env_remove("ACTIONS_ID_TOKEN_REQUEST_TOKEN")
        .env_remove("ACTIONS_ID_TOKEN_REQUEST_URL");
    for (k, v) in values.iter() {
        child.env(k, v);
    }
    drop(values);
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        let _ = child.exec();
        Err("Could not start command.")
    }
    #[cfg(not(unix))]
    {
        Ok(child
            .status()
            .map_err(|_| "Could not start command.")?
            .code()
            .unwrap_or(1))
    }
}
fn main() {
    let Some(action) = Cli::parse().command else {
        let _ = Cli::command().print_help();
        return;
    };
    match run(action) {
        Ok(code) => std::process::exit(code),
        Err(e) => {
            eprintln!("upass: {e}");
            std::process::exit(1)
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn command_tree() {
        Cli::command().debug_assert();
        for s in [
            "run --env A=x --service --desktop -- /bin/test",
            "run --env A=x --env-file f -- /bin/test",
            "run --env A=x /bin/test",
            "run --service --vault v --env A=x -- /bin/test",
            "run -- /bin/test",
            "server --bind 127.0.0.1:1 --provision",
        ] {
            assert!(
                Cli::try_parse_from(std::iter::once("upass").chain(s.split_whitespace())).is_err(),
                "{s}"
            )
        }
        let Some(Action::Run(args)) = Cli::try_parse_from([
            "upass",
            "run",
            "--env",
            "A=upass://1/password",
            "--",
            "/bin/test",
            "--help",
            "--",
            "-x",
        ])
        .unwrap()
        .command
        else {
            panic!()
        };
        assert_eq!(args.argv, ["/bin/test", "--help", "--", "-x"]);
    }
    #[test]
    fn binding_validation() {
        for v in [
            "a=upass://1/password",
            "A=x",
            "UPASS_SERVICE_ACCOUNT_TOKEN=upass://1/password",
        ] {
            assert!(bindings(&[v.into()]).is_err())
        }
        let one = String::from("DEMO=upass://1/custom/Test Key");
        assert!(bindings(std::slice::from_ref(&one)).is_ok());
        assert!(bindings(&[one.clone(), one]).is_err());
    }
}
