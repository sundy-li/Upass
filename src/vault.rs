//! Versions 1 (read) and 2 (read/write): magic (8) | salt (16) | nonce (12) | AES-GCM ciphertext + tag.
//! The header is AAD. KDF parameters are fixed by the version, never read from disk.
use crate::model::{Records, Result};
use aes_gcm::{
    Aes256Gcm, KeyInit, Nonce,
    aead::{Aead, Payload},
};
use argon2::{Algorithm, Argon2, Params, Version};
use fs2::FileExt;
use rand::{RngCore, rngs::OsRng};
use std::{
    collections::HashSet,
    fs::File,
    io::{Read, Write},
    path::{Path, PathBuf},
};
use tempfile::NamedTempFile;
use zeroize::Zeroizing;

const LEGACY: &[u8; 8] = b"UPASS\x01\r\n";
const MAGIC: &[u8; 8] = b"UPASS\x02\r\n";
const SHARE: &[u8; 8] = b"UPSHR\x01\r\n";
mod agent_key;
#[cfg(all(test, target_os = "macos"))]
mod agent_key_tests;
mod biometric;
#[cfg(any(target_os = "macos", target_os = "android"))]
pub(crate) use biometric::PendingUnlock;
pub use biometric::enrolled;
#[cfg(target_os = "android")]
pub(crate) use biometric::{prefer_biometric, prefers_biometric};
mod browser_trust;
mod exchange;
pub(crate) mod hosted;
pub(crate) mod removal;
mod rotation;
#[cfg(target_os = "macos")]
pub(crate) mod ssh_trust;
pub(crate) mod sync_pairing;
const MAX: u64 = 16 * 1024 * 1024;
const IO: &str = "无法读写保管库。请检查文件权限和剩余磁盘空间。";
const AUTH: &str = "无法解锁：主密码不正确，或文件已损坏。";
type Key = Zeroizing<[u8; 32]>;
fn random<const N: usize>() -> [u8; N] {
    let mut out = [0; N];
    OsRng.fill_bytes(&mut out);
    out
}
fn derive(pass: &str, salt: &[u8]) -> Result<Key> {
    let mut k = Zeroizing::new([0; 32]);
    Argon2::new(
        Algorithm::Argon2id,
        Version::V0x13,
        Params::new(65536, 3, 1, Some(32)).unwrap(),
    )
    .hash_password_into(pass.as_bytes(), salt, k.as_mut())
    .map_err(|_| "密钥生成失败。")?;
    Ok(k)
}
fn seal(data: &Records, k: &Key, salt: &[u8; 16]) -> Result<Vec<u8>> {
    seal_as(data, k, salt, MAGIC)
}
fn seal_as(data: &Records, k: &Key, salt: &[u8; 16], magic: &[u8; 8]) -> Result<Vec<u8>> {
    let plain = Zeroizing::new(serde_json::to_vec(data).map_err(|_| IO)?);
    if plain.len() as u64 + 52 > MAX {
        return Err("保管库超过 16 MiB 上限。");
    }
    let nonce = random::<12>();
    let mut out = magic.to_vec();
    out.extend(salt);
    out.extend(nonce);
    let cipher = Aes256Gcm::new_from_slice(k.as_ref()).unwrap();
    let ct = cipher
        .encrypt(
            Nonce::from_slice(&nonce),
            Payload {
                msg: &plain,
                aad: &out,
            },
        )
        .map_err(|_| IO)?;
    out.extend(ct);
    Ok(out)
}
pub(crate) fn has_vault_header(bytes: &[u8]) -> bool {
    bytes.len() >= 52 && (bytes.starts_with(MAGIC) || bytes.starts_with(LEGACY))
}
fn open(bytes: &[u8], pass: &str) -> Result<(Records, Key, [u8; 16])> {
    if !has_vault_header(bytes) {
        return Err("无法识别保管库格式，文件未被更改。");
    }
    let salt: [u8; 16] = bytes[8..24].try_into().unwrap();
    let k = derive(pass, &salt[..])?;
    let data = decode(bytes, &k)?;
    Ok((data, k, salt))
}
fn decode(bytes: &[u8], k: &Key) -> Result<Records> {
    if bytes.len() < 52 {
        return Err(AUTH);
    }
    let cipher = Aes256Gcm::new_from_slice(k.as_ref()).unwrap();
    let plain = Zeroizing::new(
        cipher
            .decrypt(
                Nonce::from_slice(&bytes[24..36]),
                Payload {
                    msg: &bytes[36..],
                    aad: &bytes[..36],
                },
            )
            .map_err(|_| AUTH)?,
    );
    let data: Records =
        serde_json::from_slice(&plain).map_err(|_| "已解密，但保管库内容格式不受支持或不完整。")?;
    let mut ids = HashSet::new();
    if data.entries.len() > 10_000
        || data
            .entries
            .iter()
            .any(|e| !ids.insert(e.id) || e.validate().is_err())
    {
        return Err("保管库内容不完整。");
    }
    Ok(data)
}
fn read(path: &Path) -> Result<Vec<u8>> {
    let f = File::open(path).map_err(|_| IO)?;
    if !f.metadata().map_err(|_| IO)?.is_file() {
        return Err(IO);
    }
    let mut b = Vec::new();
    f.take(MAX + 1).read_to_end(&mut b).map_err(|_| IO)?;
    if b.len() as u64 > MAX {
        return Err("文件超过 16 MiB 上限。");
    }
    Ok(b)
}
pub(crate) fn write(path: &Path, data: &[u8], new: bool) -> Result<()> {
    let dir = path.parent().ok_or(IO)?;
    let mut t = NamedTempFile::new_in(dir).map_err(|_| IO)?;
    t.write_all(data)
        .and_then(|_| t.as_file().sync_all())
        .map_err(|_| IO)?;
    if new {
        t.persist_noclobber(path)
            .map_err(|_| "无法创建文件，目标可能已存在。")?;
    } else {
        t.persist(path).map_err(|_| IO)?;
    }
    let _ = File::open(dir).and_then(|d| d.sync_all());
    Ok(())
}
pub fn home() -> Result<PathBuf> {
    // Native UI tests use a private temporary root, never a developer's real library.
    #[cfg(debug_assertions)]
    if let Some(value) = std::env::var_os("UPASS_QA_ROOT") {
        let path = PathBuf::from(value);
        return if path.is_absolute() {
            Ok(path)
        } else {
            Err(IO)
        };
    }
    #[cfg(target_os = "macos")]
    {
        Ok(PathBuf::from(std::env::var_os("HOME").ok_or(IO)?)
            .join("Library/Application Support/Upass"))
    }
    #[cfg(windows)]
    {
        std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .map(|p| p.join("Upass"))
            .ok_or(IO)
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        nsh_core::prelude::data_dir()
            .filter(|p| p.is_absolute())
            .ok_or(IO)
    }
}
pub fn exists(dir: &Path) -> bool {
    dir.join("personal.upass").symlink_metadata().is_ok()
}
fn guard(dir: &Path) -> Result<File> {
    crate::private_fs::dir()
        .recursive(true)
        .create(dir)
        .map_err(|_| IO)?;
    let f = crate::private_fs::file()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(dir.join("vault.lock"))
        .map_err(|_| IO)?;
    FileExt::try_lock_exclusive(&f)
        .map_err(|_| "保管库已在另一个 Upass 窗口中打开。请先锁定或退出该窗口。")?;
    Ok(f)
}
pub fn check_new(pass: &str, confirm: &str) -> Result<()> {
    if pass.chars().count() < 12 {
        return Err("主密码至少需要 12 个字符。推荐使用一组较长的随机词语。");
    }
    if pass != confirm {
        return Err("两次输入的主密码不一致。");
    }
    Ok(())
}
struct Disk {
    path: PathBuf,
    _guard: File,
    key: Key,
    salt: [u8; 16],
    last: Vec<u8>,
}
#[cfg(test)]
#[test]
fn independent_v2_unicode_restore_and_unlock() {
    // Independent argon2-cffi + cryptography fixture; exact UTF-8, including trailing space.
    let bytes = data_encoding::HEXLOWER.decode(b"5550415353020d0a000102030405060708090a0b0c0d0e0f000102030405060708090a0b4d0889aff062b1329beb81c6c45784bd18ab6e592fa11892ccb46d3fda54cdc39299d709365e953fc5cb2ee9bc8b15ae808022").unwrap();
    let pass = "首🔑 e\u{301} ! ";
    let dir = tempfile::tempdir().unwrap();
    assert!(Session::restore_bytes(dir.path(), bytes.clone(), pass.trim_end()).is_err());
    assert!(!exists(dir.path()));
    let s = VerifiedSnapshot::verify(bytes.clone(), pass)
        .unwrap()
        .install(dir.path())
        .unwrap();
    assert_eq!(s.data.labels, ["fixture"]);
    drop(s);
    assert!(Session::restore_bytes(dir.path(), bytes, pass).is_err());
    let mut times = vec![];
    for _ in 0..5 {
        let start = std::time::Instant::now();
        assert_eq!(
            Session::unlock(dir.path(), pass).unwrap().data.labels,
            ["fixture"]
        );
        times.push(start.elapsed().as_millis());
    }
    eprintln!("fixture file + KDF + authenticated decode (ms): {times:?}");
}
/// Authenticated restore candidate. No local vault file is created until install.
pub(crate) struct VerifiedSnapshot {
    bytes: Vec<u8>,
    data: Records,
    key: Key,
    salt: [u8; 16],
}
impl VerifiedSnapshot {
    pub(crate) fn verify(bytes: Vec<u8>, pass: &str) -> Result<Self> {
        if bytes.len() as u64 > MAX {
            return Err(IO);
        }
        let (data, key, salt) = open(&bytes, pass)?;
        Ok(Self {
            bytes,
            data,
            key,
            salt,
        })
    }
    pub(crate) fn install(self, dir: &Path) -> Result<Session> {
        let g = guard(dir)?;
        let path = dir.join("personal.upass");
        write(&path, &self.bytes, true)?;
        Ok(Session {
            data: self.data,
            disk: Some(Disk {
                path,
                _guard: g,
                key: self.key,
                salt: self.salt,
                last: self.bytes,
            }),
        })
    }
}
pub struct Session {
    pub data: Records,
    disk: Option<Disk>,
}
impl Session {
    #[cfg(target_os = "macos")]
    pub(crate) fn receipt_key(&self) -> Result<Key> {
        use hmac::{Hmac, Mac};
        let disk = self.disk.as_ref().ok_or(IO)?;
        let mut mac =
            <Hmac<sha2::Sha256> as Mac>::new_from_slice(disk.key.as_ref()).map_err(|_| IO)?;
        mac.update(b"Upass CI rotation receipts v1\0");
        Ok(Zeroizing::new(mac.finalize().into_bytes().into()))
    }
    #[cfg(test)]
    pub fn demo() -> Self {
        Self::demo_localized(false)
    }
    pub fn demo_localized(english: bool) -> Self {
        Self {
            data: Records::demo_localized(english),
            disk: None,
        }
    }
    pub fn is_demo(&self) -> bool {
        self.disk.is_none()
    }
    pub fn create(dir: &Path, pass: &str) -> Result<Self> {
        check_new(pass, pass)?;
        let g = guard(dir)?;
        let path = dir.join("personal.upass");
        let salt = random();
        let key = derive(pass, &salt)?;
        let data = Records::default();
        let last = seal(&data, &key, &salt)?;
        write(&path, &last, true)?;
        Ok(Self {
            data,
            disk: Some(Disk {
                path,
                _guard: g,
                key,
                salt,
                last,
            }),
        })
    }
    pub fn unlock(dir: &Path, pass: &str) -> Result<Self> {
        let g = guard(dir)?;
        let path = dir.join("personal.upass");
        let last = read(&path)?;
        let (data, key, salt) = open(&last, pass)?;
        Ok(Self {
            data,
            disk: Some(Disk {
                path,
                _guard: g,
                key,
                salt,
                last,
            }),
        })
    }
    pub fn restore(dir: &Path, source: &Path, pass: &str) -> Result<Self> {
        Self::restore_bytes(dir, read(source)?, pass)
    }
    pub(crate) fn restore_bytes(dir: &Path, last: Vec<u8>, pass: &str) -> Result<Self> {
        VerifiedSnapshot::verify(last, pass)?.install(dir)
    }
    pub fn transact(&mut self, f: impl FnOnce(&mut Records) -> Result<()>) -> Result<()> {
        let mut next = self.data.clone();
        f(&mut next)?;
        if let Some(d) = &mut self.disk {
            let bytes = seal(&next, &d.key, &d.salt)?;
            d.replace(bytes)?;
        }
        self.data = next;
        Ok(())
    }
    pub fn rekey(&mut self, old: &str, new: &str, confirm: &str) -> Result<()> {
        let d = self.disk.as_ref().ok_or("演示库没有主密码。")?;
        check_new(new, confirm)?;
        let _verified = open(&d.last, old)?;
        self.disable_biometry()?;
        // A rekey needs a new server slot; never reuse its old bearer credential.
        self.forget_pairing()?;
        self.forget_browser()?;
        let d = self.disk.as_mut().unwrap();
        let salt = random();
        let key = derive(new, &salt)?;
        let mut next = self.data.clone();
        agent_key::rewrap(&mut next, &d.key, &key)?;
        let bytes = seal(&next, &key, &salt)?;
        d.replace(bytes)?;
        self.data = next;
        d.key = key;
        d.salt = salt;
        Ok(())
    }
    pub(crate) fn portable_bytes(&self) -> Result<Zeroizing<Vec<u8>>> {
        #[derive(serde::Serialize)]
        struct Export<'a> {
            format: &'static str,
            version: u8,
            vault: &'a Records,
        }
        let mut export = self.data.clone();
        for e in &mut export.entries {
            e.agent_key = None;
        }
        let bytes = Zeroizing::new(
            serde_json::to_vec_pretty(&Export {
                format: "upass-portable",
                version: 1,
                vault: &export,
            })
            .map_err(|_| IO)?,
        );
        Ok(bytes)
    }
    pub fn export_json(&self, path: &Path) -> Result<()> {
        write(path, &self.portable_bytes()?, true)
    }
    #[cfg(target_os = "android")]
    pub fn backup_bytes(&self) -> Result<Zeroizing<Vec<u8>>> {
        Ok(Zeroizing::new(self.disk.as_ref().ok_or(IO)?.last.clone()))
    }
    pub fn backup(&self, path: &Path) -> Result<()> {
        let d = self.disk.as_ref().ok_or("演示库不写入磁盘。")?;
        write(path, &d.last, true)
    }
}
impl Disk {
    fn replace(&mut self, bytes: Vec<u8>) -> Result<()> {
        if read(&self.path)? != self.last {
            return Err("磁盘上的保管库已变化。为避免覆盖，请锁定后重新打开。");
        }
        write(&self.path, &bytes, false)?;
        self.last = bytes;
        Ok(())
    }
}
#[cfg(test)]
mod version_tests {
    use super::*;
    #[test]
    fn reading_legacy_does_not_rewrite_until_saved() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("personal.upass");
        let pass = "example vault test";
        let salt = random();
        let key = derive(pass, &salt).unwrap();
        let bytes = seal_as(&Records::demo(), &key, &salt, LEGACY).unwrap();
        write(&path, &bytes, true).unwrap();
        let mut s = Session::unlock(dir.path(), pass).unwrap();
        assert_eq!(read(&path).unwrap(), bytes);
        let count = s.data.entries.len();
        s.transact(|_| Ok(())).unwrap();
        assert!(read(&path).unwrap().starts_with(MAGIC));
        drop(s);
        assert_eq!(
            Session::unlock(dir.path(), pass)
                .unwrap()
                .data
                .entries
                .len(),
            count
        );
    }
}
