//! One encrypted snapshot per changed UTC day, newest seven days retained per vault.
use super::*;
use chrono::{NaiveDate, Utc};
use std::fs;
const ERROR: &str = "自动备份失败；请检查备份位置或重新选择目录。";
impl Session {
    pub fn backup_location(&self) -> Result<PathBuf> {
        let d = self.disk.as_ref().ok_or(ERROR)?;
        let cfg = d.path.with_file_name("backup-location.json");
        match fs::read(cfg) {
            Ok(v) => {
                let p: PathBuf = serde_json::from_slice(&v).map_err(|_| ERROR)?;
                let owned_name = p
                    .file_name()
                    .and_then(|n| n.to_str())
                    .and_then(|n| n.strip_prefix("Upass-backups-"))
                    .is_some_and(|s| s.len() == 16 && s.bytes().all(|b| b.is_ascii_hexdigit()));
                if !owned_name
                    || !p.is_absolute()
                    || !fs::symlink_metadata(&p).is_ok_and(|m| m.is_dir())
                {
                    return Err(ERROR);
                }
                Ok(p)
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                let p = d.path.with_file_name("automatic-backups");
                DirBuilder::new()
                    .mode(0o700)
                    .recursive(true)
                    .create(&p)
                    .map_err(|_| ERROR)?;
                if !fs::symlink_metadata(&p).is_ok_and(|m| m.is_dir()) {
                    return Err(ERROR);
                }
                Ok(p)
            }
            Err(_) => Err(ERROR),
        }
    }
    pub fn choose_backup_location(&self, dir: &Path) -> Result<()> {
        let d = self.disk.as_ref().ok_or(ERROR)?;
        let p = dir
            .canonicalize()
            .map_err(|_| ERROR)?
            .join(format!("Upass-backups-{:016x}", rand::random::<u64>()));
        DirBuilder::new()
            .mode(0o700)
            .create(&p)
            .map_err(|_| ERROR)?;
        rotate(&p, &d.last, Utc::now().date_naive())?;
        write(
            &d.path.with_file_name("backup-location.json"),
            &serde_json::to_vec(&p).map_err(|_| ERROR)?,
            false,
        )
    }
    pub fn rotate_backups(&self) -> Result<()> {
        if let Some(d) = &self.disk {
            rotate(&self.backup_location()?, &d.last, Utc::now().date_naive())?;
        }
        Ok(())
    }
    pub fn latest_backup(&self) -> Result<Option<String>> {
        let p = self.backup_location()?;
        let paths = copies(&p)?;
        paths
            .last()
            .map(|(_, path)| {
                let t = fs::metadata(path)
                    .and_then(|m| m.modified())
                    .map_err(|_| ERROR)?;
                Ok(chrono::DateTime::<chrono::Local>::from(t)
                    .format("%Y-%m-%d %H:%M")
                    .to_string())
            })
            .transpose()
    }
}
fn copies(dir: &Path) -> Result<Vec<(NaiveDate, PathBuf)>> {
    let mut out = vec![];
    for f in fs::read_dir(dir).map_err(|_| ERROR)? {
        let f = f.map_err(|_| ERROR)?;
        if !f.file_type().map_err(|_| ERROR)?.is_file() {
            continue;
        }
        let name = f.file_name();
        if let Some(date) = name
            .to_str()
            .and_then(|s| s.strip_prefix("backup-"))
            .and_then(|s| s.strip_suffix(".upass"))
            .and_then(|s| NaiveDate::parse_from_str(s, "%Y-%m-%d").ok())
        {
            out.push((date, f.path()));
        }
    }
    out.sort();
    Ok(out)
}
fn rotate(dir: &Path, bytes: &[u8], date: NaiveDate) -> Result<()> {
    let list = copies(dir)?;
    if let Some((_, p)) = list.last()
        && read(p)? == bytes
    {
        return Ok(());
    }
    let dest = dir.join(format!("backup-{date}.upass"));
    write(&dest, bytes, false)?;
    if read(&dest)? != bytes {
        return Err(ERROR);
    }
    let list = copies(dir)?;
    for (_, p) in list.iter().take(list.len().saturating_sub(7)) {
        fs::remove_file(p).map_err(|_| ERROR)?;
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn seven_days_restore_on_clean_directory() {
        let a = tempfile::tempdir().unwrap();
        let b = tempfile::tempdir().unwrap();
        let c = tempfile::tempdir().unwrap();
        let mut s = Session::create(a.path(), "only for tests").unwrap();
        for day in 1..=10 {
            s.transact(|r| {
                *r = Records::demo();
                Ok(())
            })
            .unwrap();
            rotate(
                b.path(),
                &s.disk.as_ref().unwrap().last,
                NaiveDate::from_ymd_opt(2025, 5, day).unwrap(),
            )
            .unwrap();
        }
        let list = copies(b.path()).unwrap();
        assert_eq!(list.len(), 7);
        let (_, p) = list.last().unwrap();
        let restored = Session::restore(c.path(), p, "only for tests").unwrap();
        assert_eq!(restored.data.entries.len(), s.data.entries.len());
        assert_eq!(restored.data.entries[0].secret, s.data.entries[0].secret);
    }
}
