//! The bearer credential authenticates retrieval; a separate client-only key opens the grant.
use super::*;
use aes_gcm::{Aes256Gcm, KeyInit, Nonce, aead::Aead};
use data_encoding::{BASE64URL_NOPAD as B64, HEXLOWER};
#[cfg(any(target_os = "macos", test))]
use rand::{RngCore, rngs::OsRng};
#[cfg(any(target_os = "macos", test))]
use sha2::{Digest, Sha256};
const BAD: &str = "Invalid, revoked, expired, or unavailable service grant.";
fn endpoint(s: &str) -> Result<()> {
    let u = url::Url::parse(s).map_err(|_| BAD)?;
    if u.scheme() != "https"
        || !u.has_host()
        || !u.username().is_empty()
        || u.password().is_some()
        || u.fragment().is_some()
        || u.query().is_some()
        || u.path() != "/v1/service"
        || s.len() > 2048
    {
        return Err(BAD);
    }
    Ok(())
}
#[cfg(any(target_os = "macos", test))]
fn seal(url: &str, items: &[(String, String)]) -> Result<(String, Zeroizing<String>)> {
    endpoint(url)?;
    let mut auth = Zeroizing::new([0u8; 32]);
    let mut key = Zeroizing::new([0u8; 32]);
    let mut nonce = [0; 12];
    OsRng.fill_bytes(auth.as_mut());
    OsRng.fill_bytes(key.as_mut());
    OsRng.fill_bytes(&mut nonce);
    let plain = Zeroizing::new(serde_json::to_vec(items).map_err(|_| BAD)?);
    let mut body = nonce.to_vec();
    body.extend(
        Aes256Gcm::new_from_slice(key.as_ref())
            .unwrap()
            .encrypt(Nonce::from_slice(&nonce), plain.as_slice())
            .map_err(|_| BAD)?,
    );
    let bearer = Zeroizing::new(HEXLOWER.encode(auth.as_ref()));
    let decryption = Zeroizing::new(HEXLOWER.encode(key.as_ref()));
    let token = Zeroizing::new(format!(
        "usa1.{}.{}.{}",
        B64.encode(url.as_bytes()),
        bearer.as_str(),
        decryption.as_str()
    ));
    Ok((serde_json::json!({"version":1,"id":HEXLOWER.encode(&Sha256::digest(bearer.as_bytes())),"sealed":B64.encode(&body)}).to_string(),token))
}
#[cfg(target_os = "macos")]
pub fn issue(
    url: &str,
    grant: &str,
    token_file: &str,
    receipt: Option<&str>,
    vault: Option<&str>,
    refs: &Fields,
) -> Result<()> {
    use std::{io::Write, path::Path};
    endpoint(url)?;
    let source = nsh_app_upass::cli_access::ServiceSource::unlock(vault)?;
    let mut items = source.fields(refs)?;
    for (n, _) in items.iter_mut() {
        *n = refs[n].clone();
    }
    let (bundle, token) = seal(url, &items)?;
    let (_, auth, _) = parts(&token)?;
    let id = HEXLOWER.encode(&Sha256::digest(auth.as_bytes()));
    let receipt_bytes = receipt.map(|_| source.receipt(&id, refs)).transpose()?;
    let mut outputs = vec![(token_file, token.as_bytes())];
    if let (Some(p), Some(b)) = (receipt, receipt_bytes.as_ref()) {
        outputs.push((p, b.as_slice()));
    }
    outputs.push((grant, bundle.as_bytes())); // Publish the registrable bundle last.
    let err = "Use distinct new files in private directories. No existing files overwritten.";
    let mut staged = Vec::new();
    for (p, b) in outputs {
        let p = Path::new(p);
        let parent = p
            .parent()
            .filter(|s| !s.as_os_str().is_empty())
            .unwrap_or(Path::new("."))
            .canonicalize()
            .map_err(|_| err)?;
        let dest = parent.join(p.file_name().ok_or(err)?);
        if !dest
            .symlink_metadata()
            .is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound)
            || staged.iter().any(|(d, _)| d == &dest)
        {
            return Err(err);
        }
        let mut tmp = tempfile::NamedTempFile::new_in(parent).map_err(|_| err)?;
        tmp.write_all(b)
            .and_then(|_| tmp.as_file().sync_all())
            .map_err(|_| err)?;
        staged.push((dest, tmp));
    }
    for (dest, tmp) in staged {
        tmp.persist_noclobber(dest).map_err(|_|"Publication interrupted; inspect private outputs before retrying. Do not register partial output.")?;
    }
    println!("Grant ID: {id}");
    Ok(())
}
#[cfg(target_os = "macos")]
pub fn check(path: &str, vault: Option<&str>) -> Result<i32> {
    use std::{io::Read, os::unix::fs::OpenOptionsExt};
    let bad = "Expected a regular encrypted receipt (max 32 KiB).";
    let f = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)
        .map_err(|_| bad)?;
    if !f.metadata().is_ok_and(|m| m.is_file() && m.len() <= 32768) {
        return Err(bad);
    }
    let mut b = Vec::new();
    f.take(32769).read_to_end(&mut b).map_err(|_| bad)?;
    let (id, fields) = nsh_app_upass::cli_access::ServiceSource::unlock(vault)?.check(&b)?;
    let drift = fields.values().any(|s| *s != "unchanged");
    println!(
        "{}",
        serde_json::json!({"grant_id":id,"fields":fields,"server_checked":false})
    );
    Ok(if drift { 2 } else { 0 })
}
fn parts(token: &str) -> Result<(String, &str, Zeroizing<Vec<u8>>)> {
    if token.len() > 4096 {
        return Err(BAD);
    }
    let p: Vec<_> = token.split('.').collect();
    if p.len() != 4
        || p[0] != "usa1"
        || p[2].len() != 64
        || !p[2]
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        || p[3].len() != 64
    {
        return Err(BAD);
    }
    let url = String::from_utf8(B64.decode(p[1].as_bytes()).map_err(|_| BAD)?).map_err(|_| BAD)?;
    endpoint(&url)?;
    Ok((
        url,
        p[2],
        Zeroizing::new(HEXLOWER.decode(p[3].as_bytes()).map_err(|_| BAD)?),
    ))
}
fn unseal(key: &[u8], body: &[u8], refs: &Fields) -> Result<Values> {
    if !(28..=128 * 1024).contains(&body.len()) {
        return Err(BAD);
    }
    let plain = Zeroizing::new(
        Aes256Gcm::new_from_slice(key)
            .map_err(|_| BAD)?
            .decrypt(Nonce::from_slice(&body[..12]), &body[12..])
            .map_err(|_| BAD)?,
    );
    let items: Values = Zeroizing::new(serde_json::from_slice(&plain).map_err(|_| BAD)?);
    let mut out = Values::default();
    for (name, r) in refs {
        let value = &items
            .iter()
            .find(|(id, _)| id == r)
            .ok_or("Field not granted to this service account.")?
            .1;
        out.push((name.clone(), value.clone()));
    }
    Ok(out)
}
pub fn fetch(token: &str, refs: &Fields) -> Result<Values> {
    fetch_tls(token, refs, ureq::tls::TlsConfig::default())
}
fn fetch_tls(token: &str, refs: &Fields, tls: ureq::tls::TlsConfig) -> Result<Values> {
    let (url, auth, key) = parts(token)?;
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .tls_config(tls)
        .https_only(true)
        .max_redirects(0)
        .timeout_global(Some(std::time::Duration::from_secs(15)))
        .build()
        .into();
    let mut request = agent
        .get(url)
        .header("Authorization", format!("Bearer {auth}"));
    if let Some(raw) = std::env::var_os("UPASS_GITHUB_OIDC") {
        let jwt = Zeroizing::new(raw.into_string().map_err(|_| BAD)?);
        if jwt.is_empty()
            || jwt.len() > 16384
            || !jwt
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b".-_".contains(&c))
        {
            return Err(BAD);
        }
        request = request.header("X-Upass-OIDC", jwt.as_str());
    }
    let mut r = request.call().map_err(|_| BAD)?;
    if r.status().as_u16() != 200 {
        return Err(BAD);
    }
    let body = r
        .body_mut()
        .with_config()
        .limit(128 * 1024)
        .read_to_vec()
        .map_err(|_| BAD)?;
    unseal(&key, &body, refs)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "run just sync-e2e"]
    fn scoped_tls() {
        use std::{fs, process::Command};
        let url = env::var("UPASS_TEST_URL").unwrap();
        let url = url.split("/v1/").next().unwrap().to_owned() + "/v1/service";
        let pem = fs::read(env::var("UPASS_TEST_CA").unwrap()).unwrap();
        let cert = ureq::tls::Certificate::from_pem(&pem).unwrap();
        let tls = ureq::tls::TlsConfig::builder()
            .root_certs([cert].into())
            .build();
        let (grant, t) = seal(&url, &[("a".into(), "fixture only".into())]).unwrap();
        let script =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/release/upass");
        let file =
            std::path::PathBuf::from(env::var("UPASS_TEST_CA").unwrap()).with_extension("grant");
        fs::write(&file, &grant).unwrap();
        let admin = |op: &str, v: &str| {
            assert!(
                Command::new(&script)
                    .arg("server")
                    .args([op, v])
                    .status()
                    .unwrap()
                    .success()
            )
        };
        let refs = Fields::from([("VAR".into(), "a".into())]);
        admin("--service-grant", file.to_str().unwrap());
        assert_eq!(
            fetch_tls(&t, &refs, tls.clone()).unwrap()[0].1,
            "fixture only"
        );
        let json: serde_json::Value = serde_json::from_str(&grant).unwrap();
        admin("--service-revoke", json["id"].as_str().unwrap());
        assert!(fetch_tls(&t, &refs, tls).is_err());
    }
    #[test]
    fn scoped() {
        let (grant, token) = seal(
            "https://ci.test/v1/service",
            &[("a".into(), "synthetic value".into())],
        )
        .unwrap();
        assert!(!grant.contains("synthetic"));
        let (_, auth, key) = parts(&token).unwrap();
        assert!(!grant.contains(auth));
        let j: serde_json::Value = serde_json::from_str(&grant).unwrap();
        let mut body = B64
            .decode(j["sealed"].as_str().unwrap().as_bytes())
            .unwrap();
        let refs = Fields::from([("VAR".into(), "a".into())]);
        assert_eq!(unseal(&key, &body, &refs).unwrap()[0].1, "synthetic value");
        assert!(unseal(&key, &body, &Fields::from([("VAR".into(), "b".into())])).is_err());
        body[14] ^= 1;
        assert!(unseal(&key, &body, &refs).is_err());
        assert!(parts("usa1.invalid").is_err());
        assert!(endpoint("http://ci.test/v1/service").is_err());
    }
}
