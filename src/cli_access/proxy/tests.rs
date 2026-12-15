use super::*;
const CHAT: &str = r#"{"model":"gpt-4.1-mini","messages":[{"role":"user","content":"fixture"}]}"#;
fn request(port: u16, token: &str, path: &str, body: &str, extra: &str) -> std::io::Result<String> {
    let mut s = TcpStream::connect((std::net::Ipv4Addr::LOCALHOST, port))?;
    s.set_read_timeout(Some(Duration::from_secs(5)))?;
    write!(
        s,
        "POST {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nContent-Type: application/json\r\nAuthorization: Bearer {token}\r\n{extra}Content-Length: {}\r\n\r\n{body}",
        body.len()
    )?;
    let mut r = String::new();
    s.read_to_string(&mut r)?;
    Ok(r)
}
#[test]
fn loopback_scope_quota_and_revocation() {
    let (g, p, t) = serve(
        "synthetic-key",
        crate::privacy::lock_generation(),
        |k, b| {
            assert_eq!(k, "synthetic-key");
            let v: serde_json::Value = serde_json::from_slice(b).unwrap();
            assert_eq!(v["store"], false);
            assert_eq!(v["max_completion_tokens"], 512);
            Ok(Zeroizing::new(b"{\"ok\":true}".to_vec()))
        },
    )
    .unwrap();
    for (token, path, extra) in [
        ("not-authorized", PATH, ""),
        (&t[..], "/v1/files", ""),
        (&t[..], PATH, "Origin: http://localhost\r\n"),
    ] {
        assert!(
            request(p, token, path, CHAT, extra)
                .unwrap()
                .starts_with("HTTP/1.1 403")
        );
    }
    let resp = request(p, &t, PATH, CHAT, "").unwrap();
    assert!(resp.ends_with("{\"ok\":true}"));
    assert!(!resp.contains("synthetic-key"));
    assert_eq!(g.0.lock().unwrap().remaining, 7);
    // Same owner drop used by Store::lock, Store::begin and menu revocation.
    let state = g.0.clone();
    drop(g);
    assert!(state.lock().unwrap().claim().is_err());
    assert!(!request(p, &t, PATH, CHAT, "").is_ok_and(|s| s.starts_with("HTTP/1.1 200")));
}
#[test]
fn expiry_generation_and_quota_fail_closed() {
    let now = Instant::now();
    let mut l = Lease {
        key: Some(Zeroizing::new("fixture".into())),
        generation: crate::privacy::lock_generation(),
        until: now,
        remaining: 1,
    };
    assert!(l.claim().is_err());
    l.until = now + Duration::from_secs(10);
    l.generation = l.generation.wrapping_add(1);
    assert!(l.claim().is_err());
    l.generation = crate::privacy::lock_generation();
    assert!(l.claim().is_ok());
    assert!(l.claim().is_err());
    for field in [
        "\"stream\":true",
        "\"tools\":[]",
        "\"max_completion_tokens\":513",
        "\"base_url\":\"https://example.invalid\"",
    ] {
        assert!(payload(CHAT.replacen('{', &format!("{{{field},"), 1).as_bytes()).is_err());
    }
}
