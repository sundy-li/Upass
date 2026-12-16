//! A per-installation grant. Only a random nonce lives on disk; the bridge key
//! requires the unlocked vault key AND the absolute local vault path.
use super::*;
use hmac::{Hmac, Mac};
pub(super) const FILE: &str = "browser-trust-v1.local";
impl Session {
    fn browser_key(&self, nonce: &[u8; 32]) -> Result<Key> {
        let d = self.disk.as_ref().ok_or(IO)?;
        let mut mac = <Hmac<sha2::Sha256> as Mac>::new_from_slice(d.key.as_ref()).unwrap();
        mac.update(b"Upass local browser trust v1\0");
        mac.update(d.path.as_os_str().as_encoded_bytes());
        mac.update(nonce);
        Ok(Zeroizing::new(mac.finalize().into_bytes().into()))
    }
    pub(crate) fn enroll_browser(&self) -> Result<Key> {
        let nonce = random::<32>();
        let key = self.browser_key(&nonce)?;
        write(
            &self.disk.as_ref().ok_or(IO)?.path.with_file_name(FILE),
            &nonce,
            false,
        )?;
        Ok(key)
    }
    pub(crate) fn trusted_browser(&self) -> Result<Option<Key>> {
        let Some(d) = &self.disk else { return Ok(None) };
        let path = d.path.with_file_name(FILE);
        match path.symlink_metadata() {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Ok(m) if m.is_file() && m.len() == 32 => self
                .browser_key(&read(&path)?.try_into().map_err(|_| IO)?)
                .map(Some),
            _ => Err(IO),
        }
    }
    pub(crate) fn forget_browser(&self) -> Result<()> {
        match std::fs::remove_file(self.disk.as_ref().ok_or(IO)?.path.with_file_name(FILE)) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            _ => Err(IO),
        }
    }
}
#[test]
fn grants_are_per_vault_and_path_and_outside_snapshots() {
    let a = tempfile::tempdir().unwrap();
    let b = tempfile::tempdir().unwrap();
    let pass = "test-only password";
    let s = Session::create(a.path(), pass).unwrap();
    let original = read(&a.path().join("personal.upass")).unwrap();
    let key = s.enroll_browser().unwrap();
    drop(s);
    let mut s = Session::unlock(a.path(), pass).unwrap();
    assert_eq!(*s.trusted_browser().unwrap().unwrap(), *key);
    assert_eq!(read(&a.path().join("personal.upass")).unwrap(), original);
    let other = Session::restore_bytes(b.path(), original, pass).unwrap();
    assert!(other.trusted_browser().unwrap().is_none());
    std::fs::copy(a.path().join(FILE), b.path().join(FILE)).unwrap();
    assert_ne!(*other.trusted_browser().unwrap().unwrap(), *key);
    s.forget_browser().unwrap();
    assert!(s.trusted_browser().unwrap().is_none());
    assert_ne!(*s.enroll_browser().unwrap(), *key);
    s.rekey(pass, "new test-only password", "new test-only password")
        .unwrap();
    assert!(s.trusted_browser().unwrap().is_none());
}
