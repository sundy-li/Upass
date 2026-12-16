use super::*;
use crate::model::Entry;
use hmac::{Hmac, Mac};
use sha2::{Digest, Sha256};
use std::{collections::HashMap, fs};
const CONFLICT: &str = "同步版本有冲突或不完整。双方文件均已保留，请在独立库中恢复核对。";
fn digest(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}
fn mac(key: &Key, parent: &str, child: &str) -> String {
    let mut derive = <Hmac<Sha256> as Mac>::new_from_slice(key.as_ref()).unwrap();
    derive.update(b"Upass v2: sync authentication key");
    let subkey = Zeroizing::new(<[u8; 32]>::from(derive.finalize().into_bytes()));
    let mut h = <Hmac<Sha256> as Mac>::new_from_slice(subkey.as_ref()).unwrap();
    h.update(b"Upass snapshot parent v1:");
    h.update(parent.as_bytes());
    h.update(child.as_bytes());
    data_encoding::HEXLOWER.encode(&h.finalize().into_bytes())
}
impl Session {
    pub fn export_share(&self, id: u64, path: &Path, pass: &str, confirm: &str) -> Result<()> {
        check_new(pass, confirm)?;
        if let Some(d) = &self.disk
            && *derive_for(pass, &d.salt, d.last.starts_with(V3))? == *d.key
        {
            return Err("请使用不同于主密码的分享口令。");
        }
        let mut e = self
            .data
            .get(id)
            .filter(|e| e.active())
            .cloned()
            .ok_or("请先恢复条目。")?;
        e.agent_key = None;
        e.history.clear();
        e.automation.clear();
        e.id = Entry::blank(e.kind).id;
        let salt = random();
        let key = derive(pass, &salt)?;
        write(
            path,
            &seal_as(
                &Records {
                    entries: vec![e],
                    labels: vec![],
                },
                &key,
                &salt,
                SHARE,
            )?,
            true,
        )
    }
    pub fn import_share(&mut self, path: &Path, pass: &str) -> Result<()> {
        let bytes = read(path)?;
        if bytes.len() < 52 || !bytes.starts_with(SHARE) {
            return Err("不是 Upass 加密分享文件。");
        }
        let key = derive(pass, &bytes[8..24])?;
        let mut r = decode(&bytes, &key)?;
        if r.entries.len() != 1 {
            return Err("分享文件必须只有一个条目。");
        }
        let mut e = r.entries.pop().unwrap();
        e.automation.clear();
        e.agent_key = None;
        e.archived = false;
        e.trashed = false;
        e.history.clear();
        self.transact(|r| {
            loop {
                e.id = Entry::blank(e.kind).id;
                if r.get(e.id).is_none() {
                    break;
                }
            }
            r.put(e)
        })
    }
    pub fn import_transaction(
        &mut self,
        apply: impl FnOnce(&mut Records) -> Result<()>,
    ) -> Result<()> {
        let mut next = self.data.clone();
        apply(&mut next)?;
        let d = self.disk.as_mut().ok_or(IO)?;
        let after = seal(&next, &d.key, &d.salt, d.last.starts_with(V3))?;
        if read(&d.path)? != d.last {
            return Err("保管库已变化，请重新预览导入。");
        }
        write(
            &d.path.with_file_name("before-import.upass"),
            &d.last,
            false,
        )?;
        d.replace(after)?;
        self.data = next;
        Ok(())
    }
    fn checkpoint(&self, name: &str) -> Result<()> {
        let d = self.disk.as_ref().ok_or(IO)?;
        write(&d.path.with_file_name(name), &d.last, false)
    }
    pub fn has_import_backup(&self) -> bool {
        self.disk
            .as_ref()
            .is_some_and(|d| d.path.with_file_name("before-import.upass").is_file())
    }
    pub fn undo_import(&mut self) -> Result<()> {
        let d = self.disk.as_ref().ok_or(IO)?;
        let bytes = read(&d.path.with_file_name("before-import.upass"))?;
        let data = d.authenticate(&bytes)?;
        self.checkpoint("before-rollback.upass")?;
        self.transact(|r| {
            *r = data;
            Ok(())
        })
    }
    /// Immutable, authenticated parent links: concurrent writers can fork but cannot overwrite one another.
    pub fn sync_folder(&mut self, folder: &Path) -> Result<&'static str> {
        let d = self.disk.as_mut().ok_or(IO)?;
        let folder = fs::canonicalize(folder).map_err(|_| IO)?;
        let dir = folder.join("Upass-Snapshots");
        fs::create_dir_all(&dir).map_err(|_| IO)?;
        let state = d.path.with_file_name("sync-state.json");
        let prior: Option<(PathBuf, String)> = match fs::read(&state) {
            Ok(b) => Some(serde_json::from_slice(&b).map_err(|_| CONFLICT)?),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(_) => return Err(IO),
        };
        let base = prior
            .as_ref()
            .filter(|(p, _)| p == &folder)
            .map(|(_, h)| h.as_str());
        if read(&d.path)? != d.last {
            return Err(CONFLICT);
        }
        let local = digest(&d.last);
        let mut chain = HashMap::new();
        let mut referenced = HashSet::new();
        for f in fs::read_dir(&dir).map_err(|_| IO)? {
            let f = f.map_err(|_| IO)?;
            let name = f.file_name();
            let Some(name) = name.to_str() else {
                return Err(CONFLICT);
            };
            if name.starts_with('.') {
                continue;
            }
            let Some(parts) = name.strip_suffix(".upass") else {
                return Err(CONFLICT);
            };
            let p: Vec<_> = parts.split('_').collect();
            if p.len() != 3
                || (p[0] != "root" && p[0].len() != 64)
                || p[1].len() != 64
                || mac(&d.key, p[0], p[1]) != p[2]
                || !f.file_type().map_err(|_| IO)?.is_file()
            {
                return Err(CONFLICT);
            }
            referenced.insert(p[0].to_owned());
            if chain
                .insert(p[1].to_owned(), (p[0].to_owned(), f.path()))
                .is_some()
            {
                return Err(CONFLICT);
            }
        }
        let heads: Vec<_> = chain
            .keys()
            .filter(|h| !referenced.contains(*h))
            .cloned()
            .collect();
        let publish = |parent: &str| {
            write(
                &dir.join(format!(
                    "{parent}_{local}_{}.upass",
                    mac(&d.key, parent, &local)
                )),
                &d.last,
                true,
            )
        };
        let (next, msg) = if chain.is_empty() {
            if base.is_some() {
                return Err(CONFLICT);
            }
            publish("root")?;
            (local, "已发布初始加密快照。")
        } else {
            if heads.len() != 1 {
                return Err(CONFLICT);
            }
            let tip = &heads[0];
            let mut cursor = tip.as_str();
            let mut seen = HashSet::new();
            while cursor != "root" {
                if !seen.insert(cursor) {
                    return Err(CONFLICT);
                }
                cursor = &chain.get(cursor).ok_or(CONFLICT)?.0;
            }
            if seen.len() != chain.len() {
                return Err(CONFLICT);
            }
            let bytes = read(&chain[tip].1)?;
            if digest(&bytes) != *tip {
                return Err(CONFLICT);
            }
            if tip == &local {
                (local, "两端版本一致。")
            } else if base == Some(tip.as_str()) {
                publish(tip)?;
                (local, "已发布新加密快照。")
            } else if seen.contains(local.as_str()) && base.is_none_or(|b| b == local) {
                let data = d.authenticate(&bytes)?;
                write(&d.path.with_file_name("before-sync.upass"), &d.last, false)?;
                d.replace(bytes)?;
                self.data = data;
                (tip.clone(), "已接收新快照，原版本已备份。")
            } else {
                return Err(CONFLICT);
            }
        };
        write(
            &state,
            &serde_json::to_vec(&(folder, next)).map_err(|_| IO)?,
            false,
        )?;
        Ok(msg)
    }
}
impl Disk {
    pub(super) fn authenticate(&self, b: &[u8]) -> Result<Records> {
        if !has_vault_header(b)
            || b.starts_with(V3) != self.last.starts_with(V3)
            || b[8..24] != self.salt
        {
            return Err("快照与当前密钥不符。请使用原主密码恢复到独立库。");
        }
        decode(b, &self.key)
    }
}
