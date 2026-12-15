//! Project files are data: never source dotenv, execute workflows, or inspect env values in Git history.
use super::{Fields, Result};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    fs,
    io::Read,
    ops::Range,
    path::Path,
    process::{Command, Stdio},
};
use zeroize::Zeroizing;
const LIMIT: usize = 256 * 1024;
const IO: &str = "Cannot read regular UTF-8 project file (max 256 KiB; no symlinks).";
const FORMAT: &str =
    "Unsupported dotenv syntax, duplicate or invalid variable. No lines or values printed.";
const REFS: &str =
    "Expected 1–8 unique, non-reserved uppercase bindings with valid Upass references.";
fn contents(path: &Path) -> Result<Zeroizing<String>> {
    if !path
        .symlink_metadata()
        .is_ok_and(|m| m.is_file() && m.len() <= LIMIT as u64)
    {
        return Err(IO);
    }
    let mut o = fs::OpenOptions::new();
    o.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        o.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
    }
    let f = o.open(path).map_err(|_| IO)?;
    if !f.metadata().is_ok_and(|m| m.is_file()) {
        return Err(IO);
    }
    let mut text = Zeroizing::new(String::new());
    f.take(LIMIT as u64 + 1)
        .read_to_string(&mut text)
        .map_err(|_| IO)?;
    if text.len() > LIMIT || text.contains('\0') {
        return Err(IO);
    }
    Ok(text)
}
fn dotenv(name: &str) -> bool {
    name == ".env"
        || name.starts_with(".env.")
        || name == ".dev.vars"
        || name.starts_with(".dev.vars.")
}
// Range excludes quotes, comments and line endings, so replacement never reformats other bytes.
fn parse(text: &str) -> Result<BTreeMap<&str, Range<usize>>> {
    let mut out = BTreeMap::new();
    let mut offset = 0;
    for raw in text.split_inclusive('\n') {
        let line = raw
            .trim_end_matches('\n')
            .trim_end_matches('\r')
            .trim_start_matches([' ', '\t']);
        let base = offset + raw.find(line).unwrap_or(0);
        offset += raw.len();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let (key, right) = line.split_once('=').ok_or(FORMAT)?;
        if !super::valid_name(key) {
            return Err(FORMAT);
        }
        let rhs = right.trim_start_matches([' ', '\t']);
        let start = base + line.len() - rhs.len();
        let (val, span, rest) = if rhs.starts_with(['\'', '"']) {
            let end = rhs[1..].find(&rhs[..1]).ok_or(FORMAT)? + 1;
            (&rhs[1..end], start + 1..start + end, &rhs[end + 1..])
        } else {
            let end = rhs.find([' ', '\t']).unwrap_or(rhs.len());
            // Loaders disagree on A=abc#def. Refuse instead of silently importing half a key.
            if rhs[..end].contains('#') {
                return Err(FORMAT);
            }
            (&rhs[..end], start..start + end, &rhs[end..])
        };
        if !(rest.trim().is_empty() || rest.trim_start().starts_with('#'))
            || val.contains(['$', '`', '\\'])
            || val.chars().any(char::is_control)
            || val.contains(['\'', '"'])
        {
            return Err(FORMAT);
        }
        if out.insert(key, span).is_some() {
            return Err(FORMAT);
        }
    }
    Ok(out)
}
fn reference(v: &str) -> bool {
    v.strip_prefix("upass://")
        .and_then(|s| s.split_once('/'))
        .is_some_and(|(id, f)| {
            id.bytes().all(|b| b.is_ascii_digit())
                && id.parse::<u64>().is_ok()
                && (matches!(f, "password" | "username")
                    || f.strip_prefix("custom/").is_some_and(|s| !s.is_empty()))
                && v.len() <= 256
                && !v.chars().any(char::is_control)
        })
}
pub fn bindings(path: &Path) -> Result<Fields> {
    let s = contents(path)?;
    let map = parse(&s)?;
    if map.is_empty() || map.len() > 8 {
        return Err(REFS);
    }
    map.into_iter()
        .map(|(name, r)| {
            let v = &s[r];
            if !reference(v) {
                return Err(REFS);
            }
            Ok((name.into(), v.into()))
        })
        .collect()
}
fn git_state(dir: &Path, name: &str) -> &'static str {
    let code = |args: &[&str]| {
        Command::new(if cfg!(unix) { "/usr/bin/git" } else { "git" })
            .current_dir(dir)
            .args(["--no-optional-locks", "-c", "core.fsmonitor=false"])
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .ok()
            .and_then(|s| s.code())
    };
    match code(&[
        "--literal-pathspecs",
        "ls-files",
        "--error-unmatch",
        "--",
        name,
    ]) {
        Some(0) => "tracked",
        Some(1) => {
            // Only query commit IDs for the selected path. Never read historical blobs.
            let log = Command::new(if cfg!(unix) { "/usr/bin/git" } else { "git" })
                .current_dir(dir)
                .args([
                    "--no-optional-locks",
                    "--literal-pathspecs",
                    "-c",
                    "core.fsmonitor=false",
                    "-c",
                    "log.showSignature=false",
                    "log",
                    "-1",
                    "--all",
                    "--format=%H",
                    "--no-patch",
                    "--",
                    name,
                ])
                .stdin(Stdio::null())
                .stderr(Stdio::null())
                .output();
            match log {
                Ok(o) if o.status.success() => {
                    if !o.stdout.is_empty() {
                        return "previously-tracked";
                    }
                }
                _ => return "unknown",
            }
            match code(&["check-ignore", "-q", "--", name]) {
                Some(0) => "ignored",
                Some(1) => "not-ignored",
                _ => "unknown",
            }
        }
        _ => "unknown",
    }
}
fn file_report(path: &Path) -> Value {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let git = git_state(path.parent().unwrap_or(Path::new(".")), &name);
    let result = contents(path).and_then(|s| {
        Ok(parse(&s)?
            .into_iter()
            .map(|(k, r)| {
                let v = &s[r];
                (
                    k.to_owned(),
                    if v.is_empty() {
                        "empty"
                    } else if reference(v) {
                        "reference-unverified"
                    } else if v.starts_with("upass://") {
                        "invalid-reference"
                    } else {
                        "literal"
                    },
                )
            })
            .collect::<BTreeMap<_, _>>())
    });
    match result {
        Ok(fields) => {
            json!({"file":name,"git":git,"variables":fields,"review_git_history_and_rotate_if_exposed":matches!(git,"tracked"|"previously-tracked")})
        }
        Err(e) => json!({"file":name,"git":git,"error":e}),
    }
}
pub fn scan(dir: &Path) -> Result<Value> {
    let dir = dir.canonicalize().map_err(|_| IO)?;
    let mut files = Vec::new();
    for entry in fs::read_dir(&dir).map_err(|_| IO)? {
        let f = entry.map_err(|_| IO)?;
        if dotenv(&f.file_name().to_string_lossy()) {
            if files.len() >= 128 {
                return Err("Too many project files.");
            }
            files.push(file_report(&f.path()));
        }
    }
    let github = dir.join(".github");
    let workflows = github.join("workflows");
    if [&github, &workflows]
        .iter()
        .all(|p| p.symlink_metadata().is_ok_and(|m| m.is_dir()))
    {
        let re =
            regex::Regex::new(r"\$\{\{\s*(?i:secrets)\.([A-Za-z_][A-Za-z_0-9]*)\s*\}\}").unwrap();
        for entry in fs::read_dir(&workflows).map_err(|_| IO)? {
            let p = entry.map_err(|_| IO)?.path();
            if !matches!(p.extension().and_then(|s| s.to_str()), Some("yaml" | "yml")) {
                continue;
            }
            if files.len() >= 256 {
                return Err("Too many project files.");
            }
            let file = p.strip_prefix(&dir).unwrap().to_string_lossy();
            files.push(match contents(&p) {
                Ok(s) => {
                    let names: std::collections::BTreeSet<_> =
                        re.captures_iter(&s).map(|c| c[1].to_owned()).collect();
                    json!({"file":file,"workflow_secret_references":names})
                }
                Err(e) => json!({"file":file,"error":e}),
            });
        }
    }
    files.sort_by(|a, b| a["file"].as_str().cmp(&b["file"].as_str()));
    Ok(json!({"files":files,"vault_checked":false}))
}
#[cfg(target_os = "macos")]
pub fn migrate(path: &Path, vault: Option<&str>, apply: bool) -> Result<()> {
    use std::{io::Write, os::unix::fs::MetadataExt};
    let name = path
        .file_name()
        .and_then(|s| s.to_str())
        .filter(|s| dotenv(s))
        .ok_or("Choose one project .env or .dev.vars file.")?;
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."))
        .canonicalize()
        .map_err(|_| IO)?;
    let path = parent.join(name);
    let meta = path.symlink_metadata().map_err(|_| IO)?;
    if meta.nlink() != 1 {
        return Err("Refusing a hard-linked file.");
    }
    let text = contents(&path)?;
    let map = parse(&text)?;
    if map.is_empty() || map.len() > 8 {
        return Err(REFS);
    }
    let mut existing = Fields::new();
    let mut values = Zeroizing::new(Vec::new());
    for (&key, r) in &map {
        let v = &text[r.clone()];
        if reference(v) {
            existing.insert(key.to_owned(), v.to_owned());
        } else if v.is_empty() || v.len() > 8192 || v.starts_with("upass://") {
            return Err("Empty, oversized, or invalid reference: file left unchanged.");
        } else {
            values.push((key.to_owned(), v.to_owned()));
        }
    }
    let git = git_state(&parent, name);
    println!(
        "{}",
        json!({"file":name,"git":git,"vault":vault.unwrap_or("私人保管库"),"to_import":values.iter().map(|v|&v.0).collect::<Vec<_>>(),"already_referenced":existing.keys().collect::<Vec<_>>()})
    );
    if matches!(git, "tracked" | "previously-tracked") {
        eprintln!(
            "Tracked file: replacing it does not erase Git history; rotate exposed credentials."
        );
    }
    if values.is_empty() {
        println!("No literals to import.");
        return Ok(());
    }
    if !apply {
        println!("Preview only. Review the file, vault and names; repeat with --apply to confirm.");
        return Ok(());
    }
    let title = format!(
        "{} / {name}",
        parent.file_name().unwrap_or_default().to_string_lossy()
    );
    let refs = nsh_app_upass::cli_access::import_project(vault, &title, &values, &existing)?;
    const SAVED: &str =
        "Vault saved, but source file not replaced. Inspect the saved item before retrying.";
    let mut tmp = tempfile::NamedTempFile::new_in(&parent).map_err(|_| SAVED)?;
    let mut by_offset: Vec<_> = map.into_iter().collect();
    by_offset.sort_by_key(|(_, r)| r.start);
    let mut last = 0;
    for (key, r) in by_offset {
        tmp.write_all(text[last..r.start].as_bytes())
            .and_then(|_| tmp.write_all(refs[key].as_bytes()))
            .map_err(|_| SAVED)?;
        last = r.end;
    }
    tmp.write_all(text[last..].as_bytes())
        .and_then(|_| tmp.as_file().sync_all())
        .map_err(|_| SAVED)?;
    let now = path.symlink_metadata().map_err(|_| SAVED)?;
    if (meta.dev(), meta.ino(), 1) != (now.dev(), now.ino(), now.nlink())
        || contents(&path).map_err(|_| SAVED)? != text
    {
        return Err(SAVED);
    }
    tmp.persist(&path).map_err(|_| SAVED)?;
    println!("Vault saved; bindings replaced with references.");
    Ok(())
}
