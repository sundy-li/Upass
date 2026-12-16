//! Optional additional GitHub Actions identity check. No remote I/O in write transactions.
use super::*;
use rusqlite::{OptionalExtension, Transaction};
use std::{
    sync::Mutex,
    time::{Duration, Instant},
};
const ISSUER: &str = "https://token.actions.githubusercontent.com";
const JWKS: &str = "https://token.actions.githubusercontent.com/.well-known/jwks";
type Policy = (String, String);
pub struct Proof {
    policy: Policy,
    jti: String,
    expires: i64,
}

pub fn bind(tx: &Transaction, id: &str, repository: u64, workflow: &str) -> Result<()> {
    let (file, branch) = workflow.split_once("@refs/heads/").ok_or(Error::Invalid)?;
    let parts: Vec<_> = file.split('/').collect();
    if repository == 0
        || workflow.len() > 512
        || branch.is_empty()
        || workflow.contains("..")
        || workflow.contains("//")
        || workflow.matches('@').count() != 1
        || !workflow
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"/._-@".contains(&b))
        || parts.len() != 5
        || parts[0].is_empty()
        || parts[2..4] != [".github", "workflows"]
        || !(file.ends_with(".yml") || file.ends_with(".yaml"))
    {
        return Err(Error::Invalid);
    }
    // Old binaries must never serve a protected snapshot as a bearer-only grant.
    if tx.execute(
        "INSERT INTO github_policy SELECT id,?,?,sealed FROM service_grants WHERE id=?",
        params![repository.to_string(), workflow, id],
    )? != 1
    {
        return Err(Error::Invalid);
    }
    tx.execute("UPDATE service_grants SET sealed=X'' WHERE id=?", [id])?;
    Ok(())
}
fn policy(db: &Connection, id: &str) -> Result<Option<Policy>> {
    Ok(db
        .query_row(
            "SELECT repository_id,workflow_ref FROM github_policy WHERE grant_id=?",
            [id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?)
}
fn keys() -> Result<Value> {
    static CACHE: Mutex<Option<(Instant, Value)>> = Mutex::new(None);
    let mut cache = CACHE.lock().map_err(|_| Error::Denied)?;
    if let Some((time, data)) = &*cache
        && time.elapsed() < Duration::from_secs(300)
    {
        return Ok(data.clone());
    }
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .https_only(true)
        .max_redirects(0)
        .timeout_global(Some(Duration::from_secs(5)))
        .build()
        .into();
    let mut response = agent.get(JWKS).call().map_err(|_| Error::Denied)?;
    if response.status().as_u16() != 200 {
        return Err(Error::Denied);
    }
    let bytes = response
        .body_mut()
        .with_config()
        .limit(262144)
        .read_to_vec()
        .map_err(|_| Error::Denied)?;
    let data: Value = serde_json::from_slice(&bytes).map_err(|_| Error::Denied)?;
    *cache = Some((Instant::now(), data.clone()));
    Ok(data)
}
fn decode(s: &str) -> Result<Vec<u8>> {
    BASE64URL_NOPAD
        .decode(s.as_bytes())
        .map_err(|_| Error::Denied)
}
fn signed(jwt: &str, load: impl FnOnce() -> Result<Value>) -> Result<Value> {
    let (message, sig) = jwt.rsplit_once('.').ok_or(Error::Denied)?;
    let (header, body) = message.split_once('.').ok_or(Error::Denied)?;
    let h: Value = serde_json::from_slice(&decode(header)?).map_err(|_| Error::Denied)?;
    let kid = h["kid"]
        .as_str()
        .filter(|v| !v.is_empty())
        .ok_or(Error::Denied)?;
    if h["alg"] != "RS256" || h.get("crit").is_some() || h.get("b64").is_some() {
        return Err(Error::Denied);
    }
    let data = load()?;
    let key = data["keys"]
        .as_array()
        .and_then(|a| {
            a.iter().find(|k| {
                k["kid"] == kid
                    && k["kty"] == "RSA"
                    && k.get("use").is_none_or(|v| v == "sig")
                    && k.get("alg").is_none_or(|v| v == "RS256")
            })
        })
        .ok_or(Error::Denied)?;
    let public = ring::signature::RsaPublicKeyComponents {
        n: decode(field(key, "n")?)?,
        e: decode(field(key, "e")?)?,
    };
    public
        .verify(
            &ring::signature::RSA_PKCS1_2048_8192_SHA256,
            message.as_bytes(),
            &decode(sig)?,
        )
        .map_err(|_| Error::Denied)?;
    serde_json::from_slice(&decode(body)?).map_err(|_| Error::Denied)
}
fn claims(id: &str, p: Policy, c: &Value) -> Result<Proof> {
    let t = now();
    let expires = c["exp"].as_i64().ok_or(Error::Denied)?;
    let issued = c["iat"].as_i64().ok_or(Error::Denied)?;
    let nbf = c["nbf"].as_i64().ok_or(Error::Denied)?;
    let jti = c["jti"]
        .as_str()
        .filter(|v| (1..=256).contains(&v.len()))
        .ok_or(Error::Denied)?;
    let (repo, _) = p.1.split_once("/.github/").ok_or(Error::Denied)?;
    let (_, branch) = p.1.split_once('@').ok_or(Error::Denied)?;
    if c["iss"] != ISSUER
        || c["aud"] != format!("upass:{id}")
        || c["repository_id"] != p.0
        || c["repository"] != repo
        || c["workflow_ref"] != p.1
        || c["ref"] != branch
        || c["event_name"] != "push"
        || c["sub"] != format!("repo:{repo}:ref:{branch}")
        || expires <= t
        || issued > t
        || nbf > t
        || issued < t - 600
        || expires > issued + 600
    {
        return Err(Error::Denied);
    }
    Ok(Proof {
        policy: p,
        jti: jti.into(),
        expires,
    })
}
pub fn verify(db: &Connection, id: &str, assertion: Option<&str>) -> Result<Option<Proof>> {
    let Some(p) = policy(db, id)? else {
        return if assertion.is_none() {
            Ok(None)
        } else {
            Err(Error::Denied)
        };
    };
    let c = signed(assertion.ok_or(Error::Denied)?, keys).map_err(|_| Error::Denied)?;
    claims(id, p, &c).map(Some)
}
pub fn consume(tx: &Transaction, id: &str, proof: Option<Proof>) -> Result<()> {
    if policy(tx, id)?.as_ref() != proof.as_ref().map(|p| &p.policy) {
        return Err(Error::Denied);
    }
    if let Some(p) = proof {
        let t = now();
        tx.execute("DELETE FROM github_uses WHERE expires<=?", [t])?;
        if p.expires <= t
            || tx.execute(
                "INSERT OR IGNORE INTO github_uses VALUES(?,?)",
                params![p.jti, p.expires],
            )? != 1
        {
            return Err(Error::Denied);
        }
    }
    Ok(())
}
#[test]
#[ignore = "requires outbound HTTPS"]
fn github_public_keys() {
    assert!(
        keys().unwrap()["keys"]
            .as_array()
            .unwrap()
            .iter()
            .any(|k| k["kty"] == "RSA" && k["n"].is_string() && k["e"].is_string())
    );
}
#[test]
#[ignore = "requires openssl"]
fn local_signature() -> Run {
    use std::process::Command;
    let dir = tempfile::tempdir()?;
    let openssl = |args: &[&str]| {
        let out = Command::new("openssl")
            .args(args)
            .current_dir(dir.path())
            .output()
            .unwrap();
        assert!(out.status.success());
        out.stdout
    };
    openssl(&["genrsa", "-out", "fixture.pem", "2048"]);
    let modulus = String::from_utf8(openssl(&[
        "rsa",
        "-in",
        "fixture.pem",
        "-modulus",
        "-noout",
    ]))?;
    let n = data_encoding::HEXUPPER.decode(modulus.trim().split_once('=').unwrap().1.as_bytes())?;
    let load = || {
        Ok(json!({"keys":[{"kid":"test","kty":"RSA","n":BASE64URL_NOPAD.encode(&n),"e":"AQAB"}]}))
    };
    let msg = format!(
        "{}.e30",
        BASE64URL_NOPAD.encode(br#"{"kid":"test","alg":"RS256"}"#)
    );
    std::fs::write(dir.path().join("input"), &msg)?;
    let sig = BASE64URL_NOPAD.encode(&openssl(&[
        "dgst",
        "-sha256",
        "-sign",
        "fixture.pem",
        "input",
    ]));
    assert_eq!(signed(&format!("{msg}.{sig}"), load)?, json!({}));
    assert!(signed(&format!("{msg}A.{sig}"), load).is_err());
    Ok(())
}
#[test]
fn policy_and_replay() -> Run {
    let mut db = Connection::open_in_memory()?;
    db.execute_batch(include_str!("schema.sql"))?;
    let tx = db.transaction()?;
    tx.execute_batch("INSERT INTO service_grants VALUES('g',X'01',9999999999)")?;
    let wf = "team/demo/.github/workflows/build.yml@refs/heads/main";
    bind(&tx, "g", 123, wf)?;
    assert!(verify(&tx, "g", None).is_err());
    assert!(consume(&tx, "g", None).is_err());
    let p = policy(&tx, "g")?.unwrap();
    let c = json!({"iss":ISSUER,"aud":"upass:g","repository_id":"123","repository":"team/demo","workflow_ref":wf,"ref":"refs/heads/main","event_name":"push","sub":"repo:team/demo:ref:refs/heads/main","iat":now(),"exp":now()+300,"nbf":now(),"jti":"one"});
    for k in [
        "aud",
        "iss",
        "repository_id",
        "workflow_ref",
        "ref",
        "sub",
        "event_name",
        "exp",
        "iat",
        "nbf",
    ] {
        let mut bad = c.clone();
        bad[k] = Value::Null;
        assert!(claims("g", p.clone(), &bad).is_err());
    }
    consume(&tx, "g", Some(claims("g", p.clone(), &c)?))?;
    assert!(consume(&tx, "g", Some(claims("g", p, &c)?)).is_err());
    tx.execute("DELETE FROM service_grants", [])?;
    assert!(
        tx.query_row("SELECT sealed IS NULL FROM github_policy", [], |r| r
            .get::<_, bool>(0))?
    );
    Ok(())
}
