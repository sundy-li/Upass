//! Local rotation receipt: authenticated reference names and field digests, never
//! a bearer token, grant decryption key or usable copy of an upstream credential.
use super::*;
use aes_gcm::{Aes256Gcm, KeyInit, Nonce, aead::Aead};
use rand::{RngCore, rngs::OsRng};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
const INVALID: &str = "Invalid receipt or different vault key. No status determined.";
#[derive(Serialize, Deserialize)]
struct Receipt {
    id: String,
    fields: Vec<(String, String, [u8; 32])>,
}
pub struct ServiceSource(vault::Session);
impl ServiceSource {
    pub fn unlock(name: Option<&str>) -> Result<Self> {
        open(name).map(Self)
    }
    pub fn fields(&self, refs: &Fields) -> Result<Values> {
        resolve_for(&self.0.data, refs, Access::Shareable)
    }
    fn cipher(&self) -> Result<Aes256Gcm> {
        Aes256Gcm::new_from_slice(self.0.receipt_key()?.as_ref()).map_err(|_| INVALID)
    }
    pub fn receipt(&self, id: &str, refs: &Fields) -> Result<Vec<u8>> {
        let items = self.fields(refs)?;
        let receipt = Receipt {
            id: id.into(),
            fields: items
                .iter()
                .map(|(n, v)| {
                    (
                        n.clone(),
                        refs[n].clone(),
                        Sha256::digest(v.as_bytes()).into(),
                    )
                })
                .collect(),
        };
        let plain = Zeroizing::new(serde_json::to_vec(&receipt).map_err(|_| INVALID)?);
        let mut nonce = [0u8; 12];
        OsRng.fill_bytes(&mut nonce);
        let mut out = b"UPRC1".to_vec();
        out.extend(nonce);
        out.extend(
            self.cipher()?
                .encrypt(Nonce::from_slice(&nonce), plain.as_slice())
                .map_err(|_| INVALID)?,
        );
        Ok(out)
    }
    pub fn check(&self, bytes: &[u8]) -> Result<(String, BTreeMap<String, &'static str>)> {
        if !(33..=32768).contains(&bytes.len()) || !bytes.starts_with(b"UPRC1") {
            return Err(INVALID);
        }
        let plain = Zeroizing::new(
            self.cipher()?
                .decrypt(Nonce::from_slice(&bytes[5..17]), &bytes[17..])
                .map_err(|_| INVALID)?,
        );
        let r: Receipt = serde_json::from_slice(&plain).map_err(|_| INVALID)?;
        if !(1..=8).contains(&r.fields.len()) {
            return Err(INVALID);
        }
        let mut result = BTreeMap::new();
        for (name, reference, hash) in r.fields {
            let status = match self.fields(&Fields::from([(name.clone(), reference)])) {
                Ok(v) if Sha256::digest(v[0].1.as_bytes())[..] == hash => "unchanged",
                Ok(_) => "changed",
                Err(_) => "unavailable",
            };
            result.insert(name, status);
        }
        Ok((r.id, result))
    }
}
