//! Model installer. This module never receives pasted text or vault data.
use super::Result;
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

pub const FILE: &str = "field-label-v1.upmodel";
const SIZE: usize = 38966;
const HASH: &str = "680ea2edb1e21261daffc24201e827e3186d4bc43466df66c22e7b05ca5b5cfa";
const INVALID: &str = "模型校验失败，请重新安装。";
pub fn path(root: &Path) -> PathBuf {
    root.join("models").join(FILE)
}
pub fn load(path: &Path) -> Result<Vec<u8>> {
    let meta = path.symlink_metadata().map_err(|_| INVALID)?;
    if !meta.is_file() || meta.len() != SIZE as u64 {
        return Err(INVALID);
    }
    let mut data = Vec::with_capacity(SIZE);
    fs::File::open(path)
        .and_then(|f| f.take(SIZE as u64 + 1).read_to_end(&mut data))
        .map_err(|_| INVALID)?;
    if data.len() != SIZE || format!("{:x}", Sha256::digest(&data)) != HASH {
        return Err(INVALID);
    }
    Ok(data)
}
pub enum Source {
    File(PathBuf),
    Https(String),
}
pub fn install(dest: &Path, source: Source) -> Result<()> {
    const ERR: &str = "无法安装字段模型。";
    let dir = dest.parent().ok_or(ERR)?;
    fs::create_dir_all(dir).map_err(|_| ERR)?;
    let mut tmp = tempfile::NamedTempFile::new_in(dir).map_err(|_| ERR)?;
    match source {
        Source::File(file) => tmp.write_all(&load(&file)?).map_err(|_| ERR)?,
        Source::Https(address) => {
            let url =
                url::Url::parse(address.trim()).map_err(|_| "请输入模型文件的 HTTPS 地址。")?;
            if url.scheme() != "https"
                || url.host_str().is_none()
                || !url.username().is_empty()
                || url.password().is_some()
            {
                return Err("请输入模型文件的 HTTPS 地址。");
            }
            let output = tmp.reopen().map_err(|_| ERR)?;
            let status = Command::new("/usr/bin/curl")
                .args([
                    "-q",
                    "--fail",
                    "--silent",
                    "--location",
                    "--max-redirs",
                    "3",
                    "--globoff",
                    "--proto",
                    "=https",
                    "--proto-redir",
                    "=https",
                    "--max-time",
                    "60",
                    "--max-filesize",
                    &SIZE.to_string(),
                    "--",
                    url.as_str(),
                ])
                .stdin(Stdio::null())
                .stdout(output)
                .stderr(Stdio::null())
                .status()
                .map_err(|_| ERR)?;
            if !status.success() {
                return Err("模型下载失败；可重试或选择本地模型包。");
            }
        }
    }
    load(tmp.path())?;
    tmp.persist(dest).map_err(|_| ERR)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reject_corruption_without_replacing_good_pack() {
        let dir = tempfile::tempdir().unwrap();
        let dest = path(dir.path());
        install(&dest, Source::File(PathBuf::from("models").join(FILE))).unwrap();
        let bad = dir.path().join("bad");
        fs::write(&bad, vec![0; SIZE]).unwrap();
        assert!(install(&dest, Source::File(bad)).is_err());
        assert!(install(&dest, Source::Https("http://localhost/model".into())).is_err());
        assert!(load(&dest).is_ok());
    }
}
