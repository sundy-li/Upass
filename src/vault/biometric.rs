use super::*;
use crate::biometry::{self, FAILED};
use sha2::{Digest, Sha256};
const WRAPPER: &str = "biometric-v1.local";
pub(super) fn id(dir: &Path, salt: &[u8; 16]) -> String {
    let mut hash = Sha256::new();
    hash.update(dir.as_os_str().as_encoded_bytes());
    hash.update(salt);
    format!("upass.v1.{:x}", hash.finalize())
}
pub fn enrolled(dir: &Path) -> bool {
    dir.join(WRAPPER).is_file()
}
// Device-local preference bound to this enrollment, never included in vault snapshots.
#[cfg(any(target_os = "android", test))]
const PREFER: &str = "prefer-biometric.local";
#[cfg(any(target_os = "android", test))]
pub(crate) fn prefers_biometric(dir: &Path) -> bool {
    read(&dir.join(PREFER)).is_ok_and(|pref| {
        read(&dir.join(WRAPPER)).is_ok_and(|blob| pref[..] == Sha256::digest(blob)[..])
    })
}
#[cfg(any(target_os = "android", test))]
pub(crate) fn prefer_biometric(dir: &Path, enable: bool) -> Result<()> {
    if enable {
        let blob = read(&dir.join(WRAPPER))?;
        if blob.is_empty() || blob.len() > 8192 {
            return Err(FAILED);
        }
        write(&dir.join(PREFER), &Sha256::digest(blob), false)
    } else {
        match std::fs::remove_file(dir.join(PREFER)) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(_) => Err(IO),
        }
    }
}
fn header(bytes: &[u8]) -> Result<[u8; 16]> {
    if bytes.len() < 52 || !(bytes.starts_with(MAGIC) || bytes.starts_with(LEGACY)) {
        return Err(AUTH);
    }
    Ok(bytes[8..24].try_into().unwrap())
}
// Do not hold vault.lock while waiting for a finger: the password path must
// be able to acquire it immediately. Finalize on the UI thread only after
// the form's epoch, selected vault and native presentation still match.
#[cfg(any(target_os = "macos", target_os = "android"))]
pub(crate) struct PendingUnlock {
    dir: PathBuf,
    blob: Vec<u8>,
    key: Key,
}
#[cfg(any(target_os = "macos", target_os = "android"))]
impl PendingUnlock {
    #[cfg(target_os = "android")]
    pub(crate) fn android(dir: PathBuf) -> Result<Self> {
        let salt = header(&read(&dir.join("personal.upass"))?)?;
        let alias = id(&dir, &salt);
        Self::prepare(dir, |blob| biometry::unwrap(blob, &alias))
    }
    pub(crate) fn prepare(dir: PathBuf, get: impl FnOnce(&[u8]) -> Result<Key>) -> Result<Self> {
        let blob = read(&dir.join(WRAPPER))?;
        if blob.is_empty() || blob.len() > 8192 {
            return Err(FAILED);
        }
        let key = get(&blob)?;
        Ok(Self { dir, blob, key })
    }
    pub(crate) fn finish(self) -> Result<Session> {
        Session::unlock_with(&self.dir, |_| {
            if read(&self.dir.join(WRAPPER))? != self.blob {
                return Err(FAILED);
            }
            Ok(self.key)
        })
    }
}
impl Session {
    pub fn enable_biometry(&self, password: &str) -> Result<()> {
        let d = self.disk.as_ref().ok_or(FAILED)?;
        open(&d.last, password)?; // Enabling an alternative credential requires the master password.
        let dir = d.path.parent().ok_or(IO)?;
        if enrolled(dir) {
            return Err("请先停用，再重新启用生物验证。");
        }
        let alias = id(dir, &d.salt);
        let blob = biometry::wrap(&d.key, &alias)?;
        if let Err(e) = write(&dir.join(WRAPPER), &blob, true) {
            let _ = biometry::revoke(&alias);
            return Err(e);
        }
        Ok(())
    }
    pub fn disable_biometry(&self) -> Result<()> {
        let d = self.disk.as_ref().ok_or(FAILED)?;
        let dir = d.path.parent().ok_or(IO)?;
        if enrolled(dir) {
            biometry::revoke(&id(dir, &d.salt))?;
            std::fs::remove_file(dir.join(WRAPPER)).map_err(|_| IO)?;
        }
        Ok(())
    }
    #[cfg(any(test, not(any(target_os = "macos", target_os = "android"))))]
    pub fn unlock_biometric(dir: &Path) -> Result<Self> {
        Self::unlock_with(dir, |salt| {
            let blob = read(&dir.join(WRAPPER))?;
            if blob.is_empty() || blob.len() > 8192 {
                return Err(FAILED);
            }
            biometry::unwrap(&blob, &id(dir, salt))
        })
    }
    fn unlock_with(dir: &Path, get: impl FnOnce(&[u8; 16]) -> Result<Key>) -> Result<Self> {
        let g = guard(dir)?;
        let path = dir.join("personal.upass");
        let last = read(&path)?;
        let salt = header(&last)?;
        let key = get(&salt)?;
        let data = decode(&last, &key)?;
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
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn priority_is_local_opt_in_and_bound_to_current_enrollment() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        assert!(!prefers_biometric(dir));
        assert!(prefer_biometric(dir, true).is_err());
        std::fs::write(dir.join(WRAPPER), b"a").unwrap();
        prefer_biometric(dir, true).unwrap();
        assert!(prefers_biometric(dir));
        std::fs::write(dir.join(WRAPPER), b"b").unwrap();
        assert!(!prefers_biometric(dir));
        prefer_biometric(dir, true).unwrap();
        prefer_biometric(dir, false).unwrap();
        assert!(!prefers_biometric(dir));
    }
    #[test]
    fn enrollment_needs_master_password_and_a_real_vault() {
        let dir = tempfile::tempdir().unwrap();
        assert!(Session::demo().enable_biometry("wrong").is_err());
        let s = Session::create(dir.path(), "temporary vault password").unwrap();
        assert_eq!(s.enable_biometry("wrong"), Err(AUTH));
        assert!(!enrolled(dir.path()));
    }
    #[test]
    fn biometric_key_is_not_transferable_between_vaults() {
        let root = tempfile::tempdir().unwrap();
        let other = root.path().join("other");
        let pass = "shared fixture password";
        let s = Session::create(root.path(), pass).unwrap();
        let first_key = s.disk.as_ref().unwrap().key.clone();
        drop(Session::create(&other, pass).unwrap());
        assert!(Session::unlock_with(&other, |_| Ok(first_key)).is_err());
        assert!(Session::unlock(&other, pass).is_ok());
    }

    #[test]
    fn invalid_local_wrapper_does_not_break_password_unlock() {
        let dir = tempfile::tempdir().unwrap();
        let pass = "temporary fixture password";
        drop(Session::create(dir.path(), pass).unwrap());
        for blob in [Vec::new(), vec![0; 8193]] {
            std::fs::write(dir.path().join(WRAPPER), blob).unwrap();
            assert!(Session::unlock_biometric(dir.path()).is_err());
            assert!(Session::unlock(dir.path(), pass).is_ok());
        }
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn pending_fingerprint_does_not_block_password_or_open_a_second_session() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        let pass = "isolated test password";
        let s = Session::create(dir, pass).unwrap();
        let key = s.disk.as_ref().unwrap().key.clone();
        drop(s);
        std::fs::write(dir.join(WRAPPER), b"fixture").unwrap();
        let mut password_session = None;
        let pending = PendingUnlock::prepare(dir.into(), |_| {
            password_session = Some(Session::unlock(dir, pass)?);
            Ok(key.clone())
        })
        .unwrap();
        assert!(pending.finish().is_err());
        drop(password_session);
        let pending = PendingUnlock::prepare(dir.into(), |_| Ok(key.clone())).unwrap();
        std::fs::write(dir.join(WRAPPER), b"different enrollment").unwrap();
        assert!(pending.finish().is_err());
        assert!(
            PendingUnlock::prepare(dir.into(), |_| Ok(key))
                .unwrap()
                .finish()
                .is_ok()
        );
    }
    #[test]
    fn key_unlock_checks_lock_ciphertext_and_rotation() {
        let t = tempfile::tempdir().unwrap();
        let dir = t.path();
        let pass = "Example passphrase";
        let s = Session::create(dir, pass).unwrap();
        let k = s.disk.as_ref().unwrap().key.clone();
        assert!(Session::unlock_with(dir, |_| panic!("prompt before acquiring lock")).is_err());
        drop(s);
        assert!(Session::unlock_with(dir, |_| Err(FAILED)).is_err());
        assert!(Session::unlock_with(dir, |_| Ok(Zeroizing::new([0; 32]))).is_err());
        let mut s = Session::unlock_with(dir, |_| Ok(k.clone())).unwrap();
        s.rekey(pass, "changed password", "changed password")
            .unwrap();
        drop(s);
        assert!(Session::unlock_with(dir, |_| Ok(k)).is_err());
        assert!(Session::unlock(dir, "changed password").is_ok());
    }
}
