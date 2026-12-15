use super::*;

const SITE: &str = "https://vault.example.test";
fn call(s: &mut Session, origin: &str, operation: Op) -> Result<Value> {
    dispatch(
        s,
        Call {
            origin: origin.into(),
            operation,
        },
    )
}
#[test]
fn list_and_release_are_origin_and_lifecycle_scoped() {
    let mut s = Session::demo();
    s.data.entries.clear();
    let mut item = Entry::blank(Kind::Email);
    item.id = u64::MAX;
    item.title = "sample".into();
    item.extra = "vault.example.test/login".into();
    item.secret = "fixture".into();
    s.data.put(item).unwrap();
    let get = || Op::Get {
        id: u64::MAX.to_string(),
    };
    let rows = call(&mut s, SITE, Op::List).unwrap();
    assert_eq!(rows["entries"][0]["id"], u64::MAX.to_string());
    assert!(rows["entries"][0].get("secret").is_none());
    assert_eq!(
        call(&mut s, SITE, get()).unwrap()["secret"],
        s.data.entries[0].secret
    );
    for other in [
        "https://vault.example.test:444",
        "https://sub.vault.example.test",
        "https://vault.example.test.invalid",
        "http://vault.example.test",
        "https://vault.example.test/path",
    ] {
        assert!(call(&mut s, other, get()).is_err());
    }
    for (kind, archived, trashed) in [
        (Kind::Card, false, false),
        (Kind::Login, true, false),
        (Kind::Login, false, true),
    ] {
        let e = &mut s.data.entries[0];
        (e.kind, e.archived, e.trashed) = (kind, archived, trashed);
        assert!(call(&mut s, SITE, get()).is_err());
        assert!(
            call(&mut s, SITE, Op::List).unwrap()["entries"]
                .as_array()
                .unwrap()
                .is_empty()
        );
    }
}
#[test]
fn release_only_selected_field_or_current_code() {
    let mut s = Session::demo();
    let item = s
        .data
        .entries
        .iter_mut()
        .find(|e| !e.otp.is_empty())
        .unwrap();
    item.extra = SITE.into();
    item.custom.push(crate::model::CustomField {
        name: "API Key".into(),
        value: "test-value".into(),
    });
    let id = item.id.to_string();
    let names = call(&mut s, SITE, Op::Fields { id: id.clone() }).unwrap();
    assert_eq!(names, json!({"names":["API Key"], "otp":true}));
    let field = || Op::Field {
        id: id.clone(),
        index: 0,
        name: "API Key".into(),
    };
    assert!(call(&mut s, "https://unrelated.test", field()).is_err());
    assert_eq!(
        call(&mut s, SITE, field()).unwrap(),
        json!({"secret":"test-value"})
    );
    let otp = call(&mut s, SITE, Op::Otp { id }).unwrap();
    assert_eq!(otp["secret"].as_str().unwrap().len(), 6);
}

#[test]
fn authenticated_packets_are_bound_to_challenge_direction_and_key() {
    let key = [0x24; 32];
    let challenge = [7; 32];
    let iv = [3; 12];
    let cipher = Aes256Gcm::new_from_slice(&key).unwrap();
    let mut aad = challenge.to_vec();
    aad.push(1);
    let mut packet = iv.to_vec();
    packet.extend(
        cipher
            .encrypt(
                Nonce::from_slice(&iv),
                Payload {
                    aad: &aad,
                    msg: br#"{"origin":"https://sample.test","op":"list"}"#,
                },
            )
            .unwrap(),
    );
    let reject = |_| panic!("unauthenticated request reached the vault");
    let reply =
        authenticated_reply(&key, &challenge, &packet, |_| Ok(json!({"entries":[]}))).unwrap();
    assert!(authenticated_reply(&key, &[8; 32], &packet, reject).is_none());
    assert!(authenticated_reply(&[0; 32], &challenge, &packet, reject).is_none());
    assert!(authenticated_reply(&key, &challenge, &reply, reject).is_none());
    packet[12] ^= 1;
    assert!(authenticated_reply(&key, &challenge, &packet, reject).is_none());
}

#[test]
fn remember_persists_without_overwriting_existing_login() {
    let dir = tempfile::tempdir().unwrap();
    let pass = "qa-only-master-passphrase";
    let mut s = Session::create(dir.path(), pass).unwrap();
    let save = |secret: &str| Op::Save {
        account: "qa".into(),
        secret: secret.into(),
    };
    assert!(call(&mut s, SITE, save("original")).is_ok());
    assert!(call(&mut s, SITE, save("replacement")).is_err());
    drop(s);
    let s = Session::unlock(dir.path(), pass).unwrap();
    assert_eq!(s.data.entries.len(), 1);
    assert_eq!(s.data.entries[0].extra, SITE);
    assert_eq!(s.data.entries[0].secret, "original");
}

#[test]
fn explicit_update_checks_origin_account_and_previous_password() {
    let mut s = Session::demo();
    call(
        &mut s,
        SITE,
        Op::Save {
            account: "fixture".into(),
            secret: "first".into(),
        },
    )
    .unwrap();
    let id = s.data.entries.iter().find(|e| e.extra == SITE).unwrap().id;
    let update = |user: &str, old: &str| Op::Update {
        id: id.to_string(),
        account: user.into(),
        previous: old.into(),
        secret: "second".into(),
    };
    assert!(call(&mut s, "https://other.test", update("fixture", "first")).is_err());
    assert!(call(&mut s, SITE, update("other", "first")).is_err());
    assert!(call(&mut s, SITE, update("fixture", "stale")).is_err());
    call(&mut s, SITE, update("fixture", "first")).unwrap();
    assert_eq!(s.data.get(id).unwrap().history[0].value, "first");
}

// For qa/chrome-extension.py only. Disposable vault and profile; no clipboard.
#[test]
#[ignore]
fn chromium_fixture() {
    let marker = std::env::var_os("UPASS_CHROME_TEST_MARKER").expect("use qa/chrome-extension.py");
    let marker = std::path::PathBuf::from(marker);
    let mut bridge = Bridge::start().unwrap();
    std::fs::write(&marker, bridge.code().as_bytes()).unwrap();
    let temp = tempfile::tempdir().unwrap();
    let pass = "isolated fixture only";
    let mut session = Some(Session::create(temp.path(), pass).unwrap());
    let until = std::time::Instant::now() + Duration::from_secs(120);
    while std::time::Instant::now() < until {
        // Simulate ending the bridge session and enabling a new pairing, without
        // driving the real desktop or clipboard. Native lock is tested separately.
        if marker.with_extension("rotate").is_file() {
            std::fs::remove_file(marker.with_extension("rotate")).unwrap();
            drop(bridge);
            bridge = Bridge::start().unwrap();
            std::fs::write(marker.with_extension("new"), bridge.code().as_bytes()).unwrap();
        }
        if marker.with_extension("enroll").is_file() {
            std::fs::remove_file(marker.with_extension("enroll")).unwrap();
            drop(bridge);
            bridge = Bridge::start().unwrap().enrollment();
            std::fs::write(
                marker.with_extension("invitation"),
                bridge.code().as_bytes(),
            )
            .unwrap();
        }
        if marker.with_extension("lock").is_file() {
            std::fs::remove_file(marker.with_extension("lock")).unwrap();
            session.take();
            bridge = bridge.park().unwrap();
        }
        if marker.with_extension("unlock").is_file() {
            std::fs::remove_file(marker.with_extension("unlock")).unwrap();
            drop(bridge);
            let s = Session::unlock(temp.path(), pass).unwrap();
            bridge = Bridge::start()
                .unwrap()
                .trust(s.trusted_browser().unwrap().unwrap());
            session = Some(s);
        }
        bridge.service(|call| {
            if let Some(s) = session.as_mut() {
                bridge.handle_session(s, call)
            } else {
                assert!(call.origin.is_empty() && matches!(call.operation, Op::Status | Op::Focus));
                if matches!(call.operation, Op::Focus) {
                    std::fs::write(marker.with_extension("focused"), []).unwrap();
                }
                Ok(json!({"locked":true}))
            }
        });
        std::thread::sleep(Duration::from_millis(10));
    }
}
