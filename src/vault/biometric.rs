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
fn header(bytes: &[u8]) -> Result<[u8; 16]> {
    if bytes.len() < 52 || !(bytes.starts_with(MAGIC) || bytes.starts_with(LEGACY)) {
        return Err(AUTH);
    }
    Ok(bytes[8..24].try_into().unwrap())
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
