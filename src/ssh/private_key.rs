//! Explicit file import only; this parser never launches a subprocess or creates a temporary plaintext file.
use super::*;
#[test]
fn import_only_supported_valid_key_files() {
    use std::process::Command;
    let tmp = tempfile::tempdir().unwrap();
    for (name, alg, pass) in [
        ("clear", "ed25519", ""),
        ("locked", "ed25519", "test-only"),
        ("unsupported", "ecdsa", ""),
    ] {
        let p = tmp.path().join(name);
        assert!(
            Command::new("/usr/bin/ssh-keygen")
                .args(["-q", "-t", alg, "-N", pass, "-f"])
                .arg(&p)
                .status()
                .unwrap()
                .success()
        );
        let has = read_seed(&p, pass).is_ok();
        assert_eq!(has, alg == "ed25519");
        assert!(read_seed(&p.with_extension("pub"), pass).is_err());
        if !pass.is_empty() {
            assert!(read_seed(&p, "bad").is_err());
            assert!(read_seed(&p, "").is_err());
        }
    }
}
use ssh_key::{Algorithm, Kdf, PrivateKey};
use std::os::unix::fs::OpenOptionsExt;
const BAD: &str = "请选择 OpenSSH 格式的 Ed25519 私钥文件，而不是 .pub、公钥证书或其他算法。";
pub(crate) fn read_seed(path: &Path, password: &str) -> Result<Zeroizing<[u8; 32]>> {
    let file = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)
        .map_err(|_| BAD)?;
    const LIMIT: u64 = 65536;
    let meta = file.metadata().map_err(|_| BAD)?;
    if !meta.is_file() || meta.len() > LIMIT {
        return Err(BAD);
    }
    let mut bytes = Zeroizing::new(Vec::with_capacity(meta.len() as usize));
    file.take(LIMIT + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| BAD)?;
    if bytes.len() as u64 > LIMIT {
        return Err(BAD);
    }
    let parsed = PrivateKey::from_openssh(bytes.as_slice()).map_err(|_| BAD)?;
    if parsed.algorithm() != Algorithm::Ed25519 {
        return Err(BAD);
    }
    let parsed = if parsed.is_encrypted() {
        if password.is_empty() {
            return Err("该私钥已加密。请先输入私钥文件口令，再选择文件。");
        }
        if !matches!(
            parsed.kdf(),
            Kdf::Bcrypt {
                rounds: 1..=256,
                ..
            }
        ) {
            return Err("此私钥的加密参数不受支持。");
        }
        parsed
            .decrypt(password)
            .map_err(|_| "私钥口令错误或加密格式不受支持。")?
    } else {
        parsed
    };
    let pair = parsed.key_data().ed25519().ok_or(BAD)?;
    let seed = Zeroizing::new(pair.private.to_bytes());
    if ed25519_dalek::SigningKey::from_bytes(&seed)
        .verifying_key()
        .to_bytes()
        != pair.public.0
    {
        return Err(BAD);
    }
    Ok(seed)
}
