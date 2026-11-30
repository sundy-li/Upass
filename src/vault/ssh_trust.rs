//! Machine-local SSH approvals. Each stored token authenticates exactly one
//! destination with the unlocked vault key. No hostnames, accounts or private
//! keys in the sidecar. Copying it to a different vault path cannot grant access.
use super::*;
use hmac::{Hmac, Mac};
use sha2::Sha256;
use std::os::unix::fs::OpenOptionsExt;

const FILE: &str = "ssh-trust-v1.local";
const LIMIT: usize = 256;
const INVALID: &str = "无法读取 SSH 信任规则，请清除后重试。";

pub(crate) struct Destination<'a> {
    pub id: u64,
    pub public: &'a [u8; 32],
    pub nonce: &'a [u8; 12],
    pub host: &'a str,
    pub user: &'a str,
}
impl Session {
    fn trust_path(&self) -> Result<PathBuf> {
        Ok(self.disk.as_ref().ok_or(AUTH)?.path.with_file_name(FILE))
    }
    fn trust_token(&self, dest: &Destination<'_>) -> Result<[u8; 32]> {
        let disk = self.disk.as_ref().ok_or(AUTH)?;
        let mut mac = <Hmac<Sha256> as Mac>::new_from_slice(disk.key.as_ref()).map_err(|_| AUTH)?;
        mac.update(b"Upass local SSH destination approval v1\0");
        for part in [
            disk.path.as_os_str().as_encoded_bytes(),
            &dest.id.to_be_bytes(),
            dest.public.as_slice(),
            dest.nonce.as_slice(),
            dest.host.as_bytes(),
            dest.user.as_bytes(),
        ] {
            mac.update(&(part.len() as u64).to_be_bytes());
            mac.update(part);
        }
        Ok(mac.finalize().into_bytes().into())
    }
    fn trust_tokens(&self) -> Result<Vec<u8>> {
        let file = match File::options()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
            .open(self.trust_path()?)
        {
            Ok(f) => f,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(vec![]),
            Err(_) => return Err(INVALID),
        };
        if !file.metadata().is_ok_and(|m| m.is_file()) {
            return Err(INVALID);
        }
        let mut buf = Vec::new();
        file.take((LIMIT * 32 + 1) as u64)
            .read_to_end(&mut buf)
            .map_err(|_| INVALID)?;
        if buf.len() > LIMIT * 32 || !buf.len().is_multiple_of(32) {
            return Err(INVALID);
        }
        Ok(buf)
    }
    pub(crate) fn trusts_destination(&self, dest: &Destination<'_>) -> bool {
        self.trust_token(dest).is_ok_and(|tag| {
            self.trust_tokens()
                .is_ok_and(|buf| buf.as_chunks::<32>().0.contains(&tag))
        })
    }
    pub(crate) fn remember_destination(&self, dest: &Destination<'_>) -> Result<()> {
        let tag = self.trust_token(dest)?;
        let mut buf = self.trust_tokens()?;
        if buf.as_chunks::<32>().0.contains(&tag) {
            return Ok(());
        }
        if buf.len() >= LIMIT * 32 {
            return Err("SSH 信任规则已满。");
        }
        buf.extend(tag);
        write(&self.trust_path()?, &buf, false)
    }
    pub(crate) fn clear_ssh_trust(&self) -> Result<()> {
        match std::fs::remove_file(self.trust_path()?) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(_) => Err(IO),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn trust_is_exact_local_and_revocable() {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join("vault");
        let s = Session::create(&dir, "synthetic vault password").unwrap();
        let d = Destination {
            id: 7,
            public: &[5; 32],
            nonce: &[1; 12],
            host: "fixture-host",
            user: "dev",
        };
        assert!(!s.trusts_destination(&d));
        s.remember_destination(&d).unwrap();
        for other in [
            Destination { user: "other", ..d },
            Destination {
                host: "different",
                ..d
            },
            Destination {
                public: &[7; 32],
                ..d
            },
            Destination {
                nonce: &[2; 12],
                ..d
            },
            Destination { id: 8, ..d },
        ] {
            assert!(!s.trusts_destination(&other));
        }
        drop(s);
        let s = Session::unlock(&dir, "synthetic vault password").unwrap();
        assert!(s.trusts_destination(&d));
        let copy = Session::restore(
            &root.path().join("copy"),
            &dir.join("personal.upass"),
            "synthetic vault password",
        )
        .unwrap();
        std::fs::copy(dir.join(FILE), copy.trust_path().unwrap()).unwrap();
        assert!(!copy.trusts_destination(&d));
        s.clear_ssh_trust().unwrap();
        assert!(!s.trusts_destination(&d));
    }
}
