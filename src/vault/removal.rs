//! Local deletion only. The personal vault shares its directory with preferences and other vaults.
use super::*;
use std::{fs, io::ErrorKind};
#[cfg(test)]
mod tests;
const UNSAFE: &str = "文件类型或路径异常，已停止删除。";
pub(crate) struct Removal {
    session: Session,
    root: PathBuf,
    name: String,
}
fn regular_or_missing(path: &Path) -> Result<bool> {
    match fs::symlink_metadata(path) {
        Ok(m) if m.is_file() => Ok(true),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(false),
        _ => Err(UNSAFE),
    }
}
fn target(root: &Path, name: &str) -> Result<PathBuf> {
    if !fs::symlink_metadata(root).is_ok_and(|m| m.is_dir()) {
        return Err(UNSAFE);
    }
    let path = crate::library::path(root, name)?;
    if !fs::symlink_metadata(&path).is_ok_and(|m| m.is_dir())
        || !regular_or_missing(&path.join("personal.upass"))?
    {
        return Err(UNSAFE);
    }
    regular_or_missing(&path.join("vault.lock"))?;
    Ok(path)
}
impl Removal {
    pub(crate) fn verify(root: PathBuf, name: String, password: &str) -> Result<Self> {
        if password.is_empty() {
            return Err(AUTH);
        }
        let dir = target(&root, &name)?;
        // Always obtain the exclusive session lock and authenticate the on-disk vault with a fresh password.
        let session = Session::unlock(&dir, password)?;
        Ok(Self {
            session,
            root,
            name,
        })
    }
    pub(crate) fn commit(self) -> Result<()> {
        let dir = target(&self.root, &self.name)?;
        let disk = self.session.disk.as_ref().ok_or(IO)?;
        if disk.path != dir.join("personal.upass") || read(&disk.path)? != disk.last {
            return Err("磁盘上的保管库已变化。为避免覆盖，请锁定后重新打开。");
        }
        let mut files = Vec::new();
        for item in fs::read_dir(&dir).map_err(|_| IO)? {
            let item = item.map_err(|_| IO)?;
            let name = item.file_name();
            let Some(name) = name.to_str() else { continue };
            let base = name
                .strip_prefix("hosted-")
                .and_then(|s| s.strip_suffix(".base"))
                .is_some_and(|s| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit()));
            let owned = base
                || matches!(
                    name,
                    "sync-pairing-v1.local"
                        | "browser-trust-v1.local"
                        | "prefer-biometric.local"
                        | "ssh-trust-v1.local"
                        | "backup-location.json"
                        | "sync-state.json"
                        | "before-v3.upass"
                        | "before-import.upass"
                        | "before-rollback.upass"
                        | "before-sync.upass"
                        | "before-hosted-sync.upass"
                        | "server-before-merge.upass"
                );
            if owned && regular_or_missing(&item.path())? {
                files.push(item.path());
            }
        }
        // Never follow the configured external backup path. Select only Upass's dated snapshots.
        let backups = dir.join("automatic-backups");
        match fs::symlink_metadata(&backups) {
            Ok(m) if m.is_dir() => {
                for item in fs::read_dir(&backups).map_err(|_| IO)? {
                    let item = item.map_err(|_| IO)?;
                    let name = item.file_name();
                    if name
                        .to_str()
                        .and_then(|s| s.strip_prefix("backup-"))
                        .and_then(|s| s.strip_suffix(".upass"))
                        .is_some_and(|s| {
                            s.len() == 10
                                && chrono::NaiveDate::parse_from_str(s, "%Y-%m-%d").is_ok()
                        })
                        && regular_or_missing(&item.path())?
                    {
                        files.push(item.path());
                    }
                }
            }
            Err(e) if e.kind() == ErrorKind::NotFound => (),
            _ => return Err(UNSAFE),
        }
        regular_or_missing(&dir.join("biometric-v1.local"))?;
        self.session.disable_biometry()?;
        for p in files {
            fs::remove_file(p).map_err(|_| IO)?;
        }
        // Main vault last, so a partial cleanup can be retried with the original password.
        // Leave vault.lock in place: unlinking an active lock would allow two independent writers.
        fs::remove_file(&disk.path).map_err(|_| IO)
    }
}
