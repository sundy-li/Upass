//! V1/V2: magic | salt | nonce | ciphertext. V3 inserts a wrapped per-snapshot key before nonce.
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
const V3: &[u8; 8] = b"UPASS\x03\r\n";
const WRAPPED_END: usize = 24 + 12 + 32 + 16;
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
    derive_for(pass, salt, false)
}
fn derive_for(pass: &str, salt: &[u8], v3: bool) -> Result<Key> {
    let (memory, iterations) = if v3 { (262144, 4) } else { (65536, 3) };
    // Bound concurrent KDF memory per process. Never downgrade on allocation failure.
    static KDF: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _permit = KDF.lock().map_err(|_| IO)?;
    let mut blocks = Zeroizing::new(Vec::new());
    blocks
        .try_reserve_exact(memory as usize)
        .map_err(|_| "密钥生成失败。")?;
    blocks.resize(memory as usize, argon2::Block::default());
    let mut k = Zeroizing::new([0; 32]);
    Argon2::new(
        Algorithm::Argon2id,
        Version::V0x13,
        Params::new(memory, iterations, 1, Some(32)).unwrap(),
    )
    .hash_password_into_with_memory(pass.as_bytes(), salt, k.as_mut(), blocks.as_mut_slice())
    .map_err(|_| "密钥生成失败。")?;
    Ok(k)
}
fn seal(data: &Records, k: &Key, salt: &[u8; 16], v3: bool) -> Result<Vec<u8>> {
    seal_as(data, k, salt, if v3 { V3 } else { MAGIC })
}
fn seal_as(data: &Records, k: &Key, salt: &[u8; 16], magic: &[u8; 8]) -> Result<Vec<u8>> {
    let plain = Zeroizing::new(serde_json::to_vec(data).map_err(|_| IO)?);
    let v3 = magic == V3;
    let overhead = if v3 { WRAPPED_END + 28 } else { 52 };
    if plain.len() + overhead > MAX as usize {
        return Err("保管库超过 16 MiB 上限。");
    }
    let nonce = random::<12>();
    let mut out = magic.to_vec();
    out.extend(salt);
    let dek;
    let payload_key = if v3 {
        dek = Zeroizing::new(random::<32>());
        let wrap_nonce = random::<12>();
        out.extend(wrap_nonce);
        let wrapped = Aes256Gcm::new_from_slice(k.as_ref())
            .unwrap()
            .encrypt(
                Nonce::from_slice(&wrap_nonce),
                Payload {
                    msg: dek.as_ref(),
                    aad: &out,
                },
            )
            .map_err(|_| IO)?;
        out.extend(wrapped);
        &dek
    } else {
        k
    };
    out.extend(nonce);
    let cipher = Aes256Gcm::new_from_slice(payload_key.as_ref()).unwrap();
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
    (bytes.len() >= 52 && (bytes.starts_with(MAGIC) || bytes.starts_with(LEGACY)))
        || (bytes.len() >= WRAPPED_END + 28 && bytes.starts_with(V3))
}
fn open(bytes: &[u8], pass: &str) -> Result<(Records, Key, [u8; 16])> {
    if !has_vault_header(bytes) {
        return Err("无法识别保管库格式，文件未被更改。");
    }
    let salt: [u8; 16] = bytes[8..24].try_into().unwrap();
    let k = derive_for(pass, &salt, bytes.starts_with(V3))?;
    let data = decode(bytes, &k)?;
    Ok((data, k, salt))
}
fn decode(bytes: &[u8], k: &Key) -> Result<Records> {
    if bytes.len() < 52 {
        return Err(AUTH);
    }
    let (cipher, pos) = if bytes.starts_with(V3) {
        if !has_vault_header(bytes) {
            return Err(AUTH);
        }
        let dek = Zeroizing::new(
            Aes256Gcm::new_from_slice(k.as_ref())
                .unwrap()
                .decrypt(
                    Nonce::from_slice(&bytes[24..36]),
                    Payload {
                        msg: &bytes[36..WRAPPED_END],
                        aad: &bytes[..36],
                    },
                )
                .map_err(|_| AUTH)?,
        );
        (
            Aes256Gcm::new_from_slice(&dek).map_err(|_| AUTH)?,
            WRAPPED_END,
        )
    } else {
        (Aes256Gcm::new_from_slice(k.as_ref()).unwrap(), 24)
    };
    let end = pos + 12;
    let plain = Zeroizing::new(
        cipher
            .decrypt(
                Nonce::from_slice(&bytes[pos..end]),
                Payload {
                    msg: &bytes[end..],
                    aad: &bytes[..end],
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
    pub(crate) fn format_version(&self) -> u8 {
        match self.disk.as_ref() {
            None => 0,
            Some(d) if d.last.starts_with(V3) => 3,
            Some(d) if d.last.starts_with(MAGIC) => 2,
            Some(_) => 1,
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
        // Mobile creation stays v2 pending low-memory hardware validation.
        let v3 = cfg!(all(
            feature = "vault-v3",
            not(any(target_os = "android", target_os = "ios"))
        ));
        let key = derive_for(pass, &salt, v3)?;
        let data = Records::default();
        let last = seal(&data, &key, &salt, v3)?;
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
            let bytes = seal(&next, &d.key, &d.salt, d.last.starts_with(V3))?;
            d.replace(bytes)?;
        }
        self.data = next;
        Ok(())
    }
    /// Prepare a separate encrypted backup. Never replace the live vault or its pairing.
    #[cfg(test)]
    fn export_v3_copy(&self, pass: &str, target: &Path) -> Result<()> {
        self.stage_v3(pass, target).map(|_| ())
    }
    #[cfg(any(test, all(feature = "vault-v3", target_os = "macos")))]
    fn stage_v3(&self, pass: &str, target: &Path) -> Result<VerifiedSnapshot> {
        let d = self.disk.as_ref().ok_or(IO)?;
        if d.last.starts_with(V3) {
            return Err("保管库已是 v3。");
        }
        if read(&d.path)? != d.last {
            return Err("保管库已变化，请重新打开。");
        }
        let (mut records, old, _) = open(&d.last, pass)?;
        let salt = random();
        let key = derive_for(pass, &salt, true)?;
        agent_key::rewrap(&mut records, &old, &key)?;
        let bytes = seal(&records, &key, &salt, true)?;
        let mut tmp = NamedTempFile::new_in(target.parent().ok_or(IO)?).map_err(|_| IO)?;
        tmp.write_all(&bytes)
            .and_then(|_| tmp.as_file().sync_all())
            .map_err(|_| IO)?;
        let saved = read(tmp.path())?;
        if saved != bytes {
            return Err(IO);
        }
        let verified = VerifiedSnapshot::verify(saved, pass)?;
        let encode = |r: &Records| serde_json::to_vec(r).map(Zeroizing::new).map_err(|_| IO);
        if encode(&records)? != encode(&verified.data)? || read(&d.path)? != d.last {
            return Err(IO);
        }
        tmp.persist_noclobber(target)
            .map_err(|_| "无法创建升级副本，目标可能已存在。")?;
        Ok(verified)
    }
    #[cfg(any(test, all(feature = "vault-v3", target_os = "macos")))]
    pub(crate) fn copy_v3(&self, root: &Path, name: &str, pass: &str) -> Result<()> {
        if name.eq_ignore_ascii_case(crate::library::PERSONAL) {
            return Err("请使用全新的保管库名称。");
        }
        let dir = crate::library::path(root, name)?;
        if dir.try_exists().map_err(|_| IO)? {
            return Err("请使用全新的保管库名称。");
        }
        let d = self.disk.as_ref().ok_or(IO)?;
        let stage = tempfile::tempdir_in(d.path.parent().ok_or(IO)?).map_err(|_| IO)?;
        let verified = self.stage_v3(pass, &stage.path().join("verified.upass"))?;
        let libs = dir.parent().ok_or(IO)?;
        crate::private_fs::dir()
            .recursive(true)
            .create(libs)
            .map_err(|_| IO)?;
        crate::private_fs::dir()
            .create(&dir)
            .map_err(|_| "请使用全新的保管库名称。")?;
        let installed = verified.install(&dir)?;
        let copy = installed.disk.as_ref().ok_or(IO)?;
        if read(&copy.path)? != copy.last {
            return Err(IO);
        }
        #[cfg(unix)]
        for path in [&dir, libs] {
            File::open(path)
                .and_then(|f| f.sync_all())
                .map_err(|_| IO)?;
        }
        Ok(())
    }
    #[cfg(any(test, all(feature = "vault-v3", target_os = "macos")))]
    pub(crate) fn upgrade_v3(&mut self, pass: &str) -> Result<()> {
        let d = self.disk.as_ref().ok_or(IO)?;
        let dir = d.path.parent().ok_or(IO)?;
        let standalone = || -> Result<()> {
            for entry in std::fs::read_dir(dir).map_err(|_| IO)? {
                let name = entry.map_err(|_| IO)?.file_name();
                let name = name.to_string_lossy();
                if name == biometric::WRAPPER
                    || name == browser_trust::FILE
                    || name == sync_pairing::FILE
                    || name == "sync-state.json"
                    || (name.starts_with("hosted-") && name.ends_with(".base"))
                {
                    return Err("仅支持独立本地库。检测到生物验证或同步配置，未升级。");
                }
            }
            Ok(())
        };
        standalone()?;
        let stage = tempfile::tempdir_in(dir).map_err(|_| IO)?;
        let target = stage.path().join("verified.upass");
        let verified = self.stage_v3(pass, &target)?;
        let backup = dir.join("before-v3.upass");
        write(&backup, &d.last, true)
            .map_err(|_| "无法创建 before-v3.upass，请检查已有备份与磁盘空间。")?;
        if read(&backup)? != d.last {
            return Err(IO);
        }
        #[cfg(unix)]
        File::open(dir).and_then(|f| f.sync_all()).map_err(|_| IO)?;
        standalone()?;
        let disk = self.disk.as_mut().ok_or(IO)?;
        disk.replace(verified.bytes)?;
        disk.key = verified.key;
        disk.salt = verified.salt;
        self.data = verified.data;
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
        let v3 = d.last.starts_with(V3);
        let key = derive_for(new, &salt, v3)?;
        let mut next = self.data.clone();
        agent_key::rewrap(&mut next, &d.key, &key)?;
        let bytes = seal(&next, &key, &salt, v3)?;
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
    #[ignore = "manual KDF timing, run alone"]
    fn compare_unlock_cost() {
        let pass = "example vault test";
        let data = Records::demo();
        for v3 in [false, true] {
            let salt = random();
            let key = derive_for(pass, &salt, v3).unwrap();
            let bytes = seal(&data, &key, &salt, v3).unwrap();
            let mut times = [0; 7];
            for time in &mut times {
                let start = std::time::Instant::now();
                let _opened = open(&bytes, pass).unwrap();
                *time = start.elapsed().as_millis();
            }
            times.sort_unstable();
            eprintln!(
                "v{} unlock ms: {times:?}, median {}",
                if v3 { 3 } else { 2 },
                times[3]
            );
        }
    }
    #[test]
    fn v3_round_trip_and_integrity() {
        let pass = "example vault test";
        let salt = random();
        let key = derive_for(pass, &salt, true).unwrap();
        let data = Records::demo();
        let bytes = seal(&data, &key, &salt, true).unwrap();
        for n in 0..WRAPPED_END + 28 {
            assert!(decode(&bytes[..n], &key).is_err());
        }
        for i in [5, 8, 24, 36, 83, 84, 96, bytes.len() - 1] {
            let mut damaged = bytes.clone();
            damaged[i] ^= 1;
            assert!(decode(&damaged, &key).is_err());
        }
        let dir = tempfile::tempdir().unwrap();
        let mut session = Session::restore_bytes(dir.path(), bytes, pass).unwrap();
        session.transact(|_| Ok(())).unwrap();
        drop(session);
        let saved = read(&dir.path().join("personal.upass")).unwrap();
        assert!(saved.starts_with(V3));
        assert_eq!(
            decode(&saved, &key).unwrap().entries.len(),
            data.entries.len()
        );
    }
    #[test]
    fn upgrade_keeps_backup_and_refuses_unsafe_replacement() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let source = root.join("personal.upass");
        let backup = root.join("before-v3.upass");
        let pass = "example vault test";
        let salt = random();
        let original = seal(
            &Records::demo(),
            &derive(pass, &salt).unwrap(),
            &salt,
            false,
        )
        .unwrap();
        write(&source, &original, true).unwrap();
        let mut session = Session::unlock(root, pass).unwrap();
        for marker in [
            biometric::WRAPPER,
            browser_trust::FILE,
            sync_pairing::FILE,
            "sync-state.json",
            "hosted-test.base",
        ] {
            let path = root.join(marker);
            write(&path, b"marker", true).unwrap();
            assert!(session.upgrade_v3(pass).is_err());
            std::fs::remove_file(path).unwrap();
        }
        assert!(session.upgrade_v3("incorrect").is_err());
        assert!(!backup.exists());
        write(&backup, b"existing", true).unwrap();
        assert!(session.upgrade_v3(pass).is_err());
        assert_eq!(read(&backup).unwrap(), b"existing");
        assert_eq!(read(&source).unwrap(), original);
        std::fs::remove_file(&backup).unwrap();
        session.upgrade_v3(pass).unwrap();
        assert_eq!(read(&backup).unwrap(), original);
        session.transact(|_| Ok(())).unwrap();
        drop(session);
        assert!(read(&source).unwrap().starts_with(V3));
        Session::unlock(root, pass).unwrap();
    }
    #[test]
    fn synced_v2_copy_preserves_source_and_requires_fresh_pairing() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let pass = "migration test passphrase";
        let salt = random();
        let bytes = seal(
            &Records::demo(),
            &derive(pass, &salt).unwrap(),
            &salt,
            false,
        )
        .unwrap();
        let mut s = Session::restore_bytes(root, bytes.clone(), pass).unwrap();
        s.save_pairing(&sync_pairing::Pairing {
            automatic: true,
            endpoint: format!("https://example.test/v1/vaults/{}", "0".repeat(32)),
            token: Zeroizing::new("ab".repeat(32)),
        })
        .unwrap();
        write(&root.join(biometric::WRAPPER), b"fixture", true).unwrap();
        assert_eq!(s.format_version(), 2);
        assert!(s.upgrade_v3(pass).is_err());
        assert!(s.copy_v3(root, "../escape", pass).is_err());
        assert!(s.copy_v3(root, "new", "wrong").is_err());
        let dest = crate::library::path(root, "new").unwrap();
        assert!(!dest.exists());
        s.copy_v3(root, "new", pass).unwrap();
        assert!(s.copy_v3(root, "new", pass).is_err());
        assert_eq!(read(&root.join("personal.upass")).unwrap(), bytes);
        assert!(s.load_pairing().unwrap().unwrap().automatic);
        let copy = Session::unlock(&dest, pass).unwrap();
        assert_eq!(copy.format_version(), 3);
        assert_eq!(copy.data.entries.len(), s.data.entries.len());
        assert!(copy.load_pairing().unwrap().is_none());
        assert!(!dest.join(biometric::WRAPPER).exists());
        assert!(!dest.join(browser_trust::FILE).exists());
    }
    #[test]
    fn migration_preserves_original_and_existing_targets() {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("personal.upass");
        let target = dir.path().join("copy.upass");
        let pass = "example vault test";
        let salt = random();
        let original = seal(
            &Records::demo(),
            &derive(pass, &salt).unwrap(),
            &salt,
            false,
        )
        .unwrap();
        write(&source, &original, true).unwrap();
        let session = Session::unlock(dir.path(), pass).unwrap();
        assert!(session.export_v3_copy("wrong", &target).is_err());
        assert!(!target.exists());
        session.export_v3_copy(pass, &target).unwrap();
        let copy = read(&target).unwrap();
        assert!(copy.starts_with(V3));
        assert!(session.export_v3_copy(pass, &target).is_err());
        assert_eq!(read(&target).unwrap(), copy);
        assert_eq!(read(&source).unwrap(), original);
    }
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
