//! Native calls return key material, never a boolean authorizing a session.
use crate::model::Result;
use zeroize::Zeroizing;
pub type Key = Zeroizing<[u8; 32]>;
pub const FAILED: &str = "生物验证未完成或已失效，请使用主密码。";
#[cfg(target_vendor = "apple")]
mod platform {
    use super::*;
    unsafe extern "C" {
        fn up_bio_available() -> bool;
        fn up_bio_wrap(key: *const u8, out: *mut u8, capacity: usize) -> usize;
        fn up_bio_unwrap(blob: *const u8, len: usize, key: *mut u8) -> bool;
    }
    pub fn available() -> bool {
        unsafe { up_bio_available() }
    }
    pub fn wrap(key: &Key, _id: &str) -> Result<Vec<u8>> {
        let mut out = vec![0; 8192];
        let n = unsafe { up_bio_wrap(key.as_ptr(), out.as_mut_ptr(), out.len()) };
        if n == 0 || n > out.len() {
            return Err(FAILED);
        }
        out.truncate(n);
        Ok(out)
    }
    pub fn unwrap(blob: &[u8], _id: &str) -> Result<Key> {
        let mut out = Zeroizing::new([0; 32]);
        unsafe { up_bio_unwrap(blob.as_ptr(), blob.len(), out.as_mut_ptr()) }
            .then_some(out)
            .ok_or(FAILED)
    }
    pub fn revoke(_id: &str) -> Result<()> {
        Ok(())
    }
}
#[cfg(target_os = "android")]
#[path = "biometry_android.rs"]
mod platform;
#[cfg(not(any(target_vendor = "apple", target_os = "android")))]
mod platform {
    use super::*;
    pub fn available() -> bool {
        false
    }
    pub fn wrap(_: &Key, _: &str) -> Result<Vec<u8>> {
        Err(FAILED)
    }
    pub fn unwrap(_: &[u8], _: &str) -> Result<Key> {
        Err(FAILED)
    }
    pub fn revoke(_: &str) -> Result<()> {
        Ok(())
    }
}
pub use platform::*;

#[cfg(target_os = "macos")]
pub mod embedded {
    use super::*;
    unsafe extern "C" {
        fn up_gate_bio_start(reason: *const std::ffi::c_char) -> u64;
        fn up_gate_bio_end(id: u64);
        fn up_gate_bio_unwrap(id: u64, blob: *const u8, len: usize, out: *mut u8) -> bool;
        fn up_gate_bio_valid(id: u64) -> bool;
    }
    pub struct Gate(pub u64);
    impl Gate {
        pub fn start(reason: &str) -> Option<Self> {
            let reason = std::ffi::CString::new(reason).ok()?;
            let id = unsafe { up_gate_bio_start(reason.as_ptr()) };
            (id != 0).then_some(Self(id))
        }
        pub fn valid(&self) -> bool {
            unsafe { up_gate_bio_valid(self.0) }
        }
    }
    impl Drop for Gate {
        fn drop(&mut self) {
            unsafe { up_gate_bio_end(self.0) }
        }
    }
    pub fn unwrap(id: u64, blob: &[u8]) -> Result<Key> {
        let mut key = Zeroizing::new([0; 32]);
        unsafe { up_gate_bio_unwrap(id, blob.as_ptr(), blob.len(), key.as_mut_ptr()) }
            .then_some(key)
            .ok_or(FAILED)
    }
}
