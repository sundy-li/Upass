//! Per-local-vault pairing, deliberately outside Records, snapshots and exports.
use super::*;
use hmac::{Hmac, Mac};

pub(super) const FILE: &str = "sync-pairing-v1.local";
const DOMAIN: &[u8] = b"Upass local sync pairing v1";
const LIMIT: u64 = 8192;
pub(crate) const SAVE_ERROR: &str = "Could not remember this sync connection on this device.";
pub(crate) const LOAD_ERROR: &str =
    "Could not read the saved sync connection. Enter the URL and token again.";

#[derive(Clone)]
pub(crate) struct Pairing {
    pub automatic: bool,
    pub endpoint: String,
    pub token: Zeroizing<String>,
}
#[cfg(test)]
#[test]
fn local_pairing_is_authenticated_private_and_forgettable() {
    let a = tempfile::tempdir().unwrap();
    let b = tempfile::tempdir().unwrap();
    let pass = "fictional pairing test";
    let mut alice = Session::create(a.path(), pass).unwrap();
    let bob = Session::create(b.path(), pass).unwrap();
    let pair = Pairing {
        automatic: true,
        endpoint: "https://example.test/v1/vaults/00000000000000000000000000000000".into(),
        token: Zeroizing::new("ab".repeat(32)),
    };
    let snapshot = read(&a.path().join("personal.upass")).unwrap();
    alice.save_pairing(&pair).unwrap();
    assert!(alice.load_pairing().unwrap().unwrap().automatic);
    assert_eq!(snapshot, read(&a.path().join("personal.upass")).unwrap());
    let path = a.path().join(FILE);
    let mut sealed = read(&path).unwrap();
    for needle in [pair.endpoint.as_bytes(), pair.token.as_bytes()] {
        assert!(!sealed.windows(needle.len()).any(|w| w == needle));
    }
    assert!(bob.load_pairing().unwrap().is_none());
    write(&b.path().join(FILE), &sealed, true).unwrap();
    assert!(bob.load_pairing().is_err());
    sealed[0] ^= 1;
    write(&path, &sealed, false).unwrap();
    assert!(alice.load_pairing().is_err());
    alice.save_pairing(&pair).unwrap();
    alice.forget_pairing().unwrap();
    alice.forget_pairing().unwrap();
    assert!(alice.load_pairing().unwrap().is_none());
    alice.save_pairing(&pair).unwrap();
    alice
        .rekey(pass, "another fixture password", "another fixture password")
        .unwrap();
    assert!(!path.exists());
    assert!(Session::demo().save_pairing(&pair).is_err());
}
fn cipher(key: &Key) -> Aes256Gcm {
    let mut mac = <Hmac<sha2::Sha256> as Mac>::new_from_slice(key.as_ref()).unwrap();
    mac.update(DOMAIN);
    let sub = Zeroizing::new(<[u8; 32]>::from(mac.finalize().into_bytes()));
    Aes256Gcm::new_from_slice(sub.as_ref()).unwrap()
}
impl Session {
    pub(crate) fn save_pairing(&self, p: &Pairing) -> Result<()> {
        let d = self.disk.as_ref().ok_or(SAVE_ERROR)?;
        let plain = Zeroizing::new(
            serde_json::to_vec(&(&p.endpoint, p.token.as_str(), p.automatic))
                .map_err(|_| SAVE_ERROR)?,
        );
        if plain.len() + 28 > LIMIT as usize {
            return Err(SAVE_ERROR);
        }
        let nonce = random::<12>();
        let mut bytes = nonce.to_vec();
        bytes.extend(
            cipher(&d.key)
                .encrypt(Nonce::from_slice(&nonce), plain.as_slice())
                .map_err(|_| SAVE_ERROR)?,
        );
        write(&d.path.with_file_name(FILE), &bytes, false).map_err(|_| SAVE_ERROR)
    }
    pub(crate) fn load_pairing(&self) -> Result<Option<Pairing>> {
        let Some(d) = &self.disk else {
            return Ok(None);
        };
        let file = match File::open(d.path.with_file_name(FILE)) {
            Ok(f) => f,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(_) => return Err(LOAD_ERROR),
        };
        let mut bytes = Vec::new();
        file.take(LIMIT + 1)
            .read_to_end(&mut bytes)
            .map_err(|_| LOAD_ERROR)?;
        if !(28..=LIMIT as usize).contains(&bytes.len()) {
            return Err(LOAD_ERROR);
        }
        let plain = Zeroizing::new(
            cipher(&d.key)
                .decrypt(Nonce::from_slice(&bytes[..12]), &bytes[12..])
                .map_err(|_| LOAD_ERROR)?,
        );
        // Existing pairings predate automatic sync. Never opt a device in on upgrade.
        let (endpoint, token, automatic) = serde_json::from_slice(&plain)
            .or_else(|_| {
                serde_json::from_slice::<(String, String)>(&plain).map(|(e, t)| (e, t, false))
            })
            .map_err(|_| LOAD_ERROR)?;
        Ok(Some(Pairing {
            endpoint,
            automatic,
            token: Zeroizing::new(token),
        }))
    }
    pub(crate) fn forget_pairing(&self) -> Result<()> {
        let d = self.disk.as_ref().ok_or(IO)?;
        match std::fs::remove_file(d.path.with_file_name(FILE)) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(_) => Err(IO),
        }
    }
}
