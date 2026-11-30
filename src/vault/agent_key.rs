use super::*;
use crate::model::AgentKey;
fn cipher(key: &Key) -> Aes256Gcm {
    use hmac::{Hmac, Mac};
    let mut mac = <Hmac<sha2::Sha256> as Mac>::new_from_slice(key.as_ref()).unwrap();
    mac.update(b"Upass SSH signing key envelope v1");
    let sub = Zeroizing::new(<[u8; 32]>::from(mac.finalize().into_bytes()));
    Aes256Gcm::new_from_slice(sub.as_ref()).unwrap()
}
fn aad(id: u64, public: &[u8; 32]) -> Vec<u8> {
    [&id.to_be_bytes()[..], public].concat()
}
fn wrap(key: &Key, id: u64, public: [u8; 32], seed: &[u8]) -> Result<AgentKey> {
    let nonce = random();
    let sealed = cipher(key)
        .encrypt(
            Nonce::from_slice(&nonce),
            Payload {
                msg: seed,
                aad: &aad(id, &public),
            },
        )
        .map_err(|_| IO)?;
    Ok(AgentKey {
        public,
        nonce,
        sealed,
    })
}
fn unwrap(key: &Key, id: u64, k: &AgentKey) -> Result<Zeroizing<Vec<u8>>> {
    cipher(key)
        .decrypt(
            Nonce::from_slice(&k.nonce),
            Payload {
                msg: &k.sealed,
                aad: &aad(id, &k.public),
            },
        )
        .map(Zeroizing::new)
        .map_err(|_| AUTH)
}
pub(super) fn rewrap(records: &mut Records, old: &Key, new: &Key) -> Result<()> {
    for e in &mut records.entries {
        if let Some(k) = &e.agent_key {
            e.agent_key = Some(wrap(new, e.id, k.public, &unwrap(old, e.id, k)?)?);
        }
    }
    Ok(())
}
#[cfg(target_os = "macos")]
impl Session {
    pub fn generate_agent_key(&mut self, id: u64) -> Result<()> {
        self.store_agent_seed(id, &Zeroizing::new(random::<32>()))
    }
    pub(crate) fn store_agent_seed(&mut self, id: u64, seed: &Zeroizing<[u8; 32]>) -> Result<()> {
        let d = self.disk.as_ref().ok_or("请先解锁真实库。")?;
        let public = ed25519_dalek::SigningKey::from_bytes(seed)
            .verifying_key()
            .to_bytes();
        if self
            .data
            .entries
            .iter()
            .any(|e| e.agent_key.as_ref().is_some_and(|k| k.public == public))
        {
            return Err("此库已保存相同的密钥，请复用已有条目。");
        }
        let key = wrap(&d.key, id, public, seed.as_ref())?;
        self.transact(|r| {
            let e = r
                .entries
                .iter_mut()
                .find(|e| {
                    e.active()
                        && matches!(
                            e.kind,
                            crate::model::Kind::Server | crate::model::Kind::SshKey
                        )
                        && e.id == id
                        && e.agent_key.is_none()
                })
                .ok_or("条目不可用或已有密钥。")?;
            e.agent_key = Some(key);
            Ok(())
        })
    }
    #[cfg(target_os = "macos")]
    pub fn signing_enrollment(&self) -> Option<Vec<u8>> {
        let dir = self.disk.as_ref()?.path.parent()?;
        read(&dir.join("biometric-v1.local"))
            .ok()
            .filter(|b| (1..=8192).contains(&b.len()))
    }
    #[cfg(target_os = "macos")]
    pub fn verify_signing_touch(&self, blob: &[u8], key: &Key) -> bool {
        self.signing_enrollment().as_deref() == Some(blob)
            && self
                .disk
                .as_ref()
                .is_some_and(|d| decode(&d.last, key).is_ok())
    }
    pub fn authorize_agent(&self, pass: &str) -> Result<()> {
        let d = self.disk.as_ref().ok_or(AUTH)?;
        if !pass.is_empty() {
            open(&d.last, pass)?;
            return Ok(());
        }
        let dir = d.path.parent().ok_or(AUTH)?;
        let blob = read(&dir.join("biometric-v1.local"))?;
        let k = crate::biometry::unwrap(&blob, &super::biometric::id(dir, &d.salt))?;
        decode(&d.last, &k)?;
        Ok(())
    }
    /// Only the explicitly confirmed GUI export calls this. Signing grants are not export grants.
    pub(crate) fn encrypted_agent_key(
        &self,
        id: u64,
        master: &str,
        phrase: &str,
        confirm: &str,
    ) -> Result<Zeroizing<String>> {
        if phrase.chars().count() < 12 || phrase.contains(['\0', '\r', '\n']) {
            return Err("文件口令至少需要 12 个字符，且不能包含换行。");
        }
        if phrase != confirm {
            return Err("两次输入的文件口令不一致。");
        }
        let d = self.disk.as_ref().ok_or(AUTH)?;
        if master.is_empty() {
            return Err(AUTH);
        }
        open(&d.last, master)?;
        let signing = self.agent_signing_key(id)?;
        let pair = ssh_key::private::Ed25519Keypair::from(&signing);
        ssh_key::PrivateKey::from(pair)
            .encrypt(&mut rand::rngs::OsRng, phrase.as_bytes())
            .and_then(|k| k.to_openssh(ssh_key::LineEnding::LF))
            .map_err(|_| "无法生成加密私钥文件。")
    }
    fn agent_signing_key(&self, id: u64) -> Result<ed25519_dalek::SigningKey> {
        let e = self
            .data
            .get(id)
            .filter(|e| {
                e.active()
                    && matches!(
                        e.kind,
                        crate::model::Kind::Server | crate::model::Kind::SshKey
                    )
            })
            .ok_or(AUTH)?;
        let k = e.agent_key.as_ref().ok_or(AUTH)?;
        let seed = unwrap(&self.disk.as_ref().ok_or(AUTH)?.key, id, k)?;
        let signing =
            ed25519_dalek::SigningKey::from_bytes(seed.as_slice().try_into().map_err(|_| AUTH)?);
        if signing.verifying_key().to_bytes() != k.public {
            return Err(AUTH);
        }
        Ok(signing)
    }
    pub fn agent_sign(&self, id: u64, msg: &[u8]) -> Result<[u8; 64]> {
        use ed25519_dalek::Signer;
        Ok(self.agent_signing_key(id)?.sign(msg).to_bytes())
    }
}
