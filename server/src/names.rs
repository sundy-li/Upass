use sha2::{Digest, Sha256};
use std::{
    io::{self, Write},
    path::{Path, PathBuf},
};

pub fn valid(name: &str) -> bool {
    !name.is_empty()
        && name.trim() == name
        && name.chars().count() <= 64
        && !name
            .chars()
            .any(|c| c.is_control() || matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}'))
}
fn folder() -> io::Result<PathBuf> {
    Ok(
        PathBuf::from(std::env::var_os("HOME").ok_or(io::ErrorKind::NotFound)?)
            .join(".config/upass"),
    )
}
fn file(db: &Path, id: &str, kind: &str) -> io::Result<PathBuf> {
    let mut h = Sha256::new();
    h.update(db.canonicalize()?.as_os_str().as_encoded_bytes());
    h.update([0]);
    h.update(id);
    Ok(folder()?
        .join("vault-names")
        .join(format!("{kind}-{:x}", h.finalize())))
}
pub fn save(db: &Path, id: &str, kind: &str, name: &str) -> io::Result<()> {
    if !valid(name) {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let path = file(db, id, kind)?;
    let dir = path.parent().unwrap();
    let mut builder = std::fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder.create(dir)?;
    if std::fs::read_to_string(&path).ok().as_deref() == Some(name) {
        return Ok(());
    }
    let mut tmp = tempfile::NamedTempFile::new_in(dir)?;
    tmp.write_all(name.as_bytes())?;
    tmp.persist(path)?;
    Ok(())
}
#[allow(dead_code)]
pub fn lookup(db: &Path, id: &str) -> Option<String> {
    ["alias", "auto"].into_iter().find_map(|kind| {
        std::fs::read_to_string(file(db, id, kind).ok()?)
            .ok()
            .filter(|s| valid(s))
    })
}
#[allow(dead_code)]
pub fn remember(endpoint: &str, name: &str) -> Option<()> {
    let config: serde_json::Value =
        serde_json::from_slice(&std::fs::read(folder().ok()?.join("server.json")).ok()?).ok()?;
    let (origin, id) = endpoint.split_once("/v1/vaults/")?;
    if origin != config["base_url"].as_str()?.trim_end_matches('/')
        || id.len() != 32
        || !id.bytes().all(|c| c.is_ascii_hexdigit())
    {
        return None;
    }
    let db = Path::new(config["database"].as_str()?);
    if !db.is_absolute() {
        return None;
    }
    save(db, id, "auto", name).ok()
}
