use super::*;
#[cfg(feature = "pq-sync")]
mod hybrid;

#[test]
fn active_item_counts() {
    use crate::{
        model::{Entry, Kind, Records},
        vault::hosted::Delta,
    };
    let mut a = Records {
        entries: vec![
            Entry::blank(Kind::Login),
            Entry::blank(Kind::Login),
            Entry::blank(Kind::Login),
        ],
        ..Default::default()
    };
    a.entries[2].trashed = true;
    let mut b = a.clone();
    b.entries[0].trashed = true;
    b.entries[1].title = "Edited".into();
    b.entries[2].trashed = false;
    assert_eq!(
        Delta::between(&a, &b),
        Delta {
            added: 1,
            deleted: 1,
            changed: 1,
            total: 2
        }
    );
    b.entries.reverse();
    assert_eq!(
        Delta::between(&b, &b),
        Delta {
            total: 2,
            ..Default::default()
        }
    );
}
#[test]
fn tailnet_proxy_selection() {
    // Proxy selection is independent of the cryptographic profile.
    let direct = |host| Remote::tailnet(&url::Url::parse(&format!("https://{host}:8443")).unwrap());
    assert!(direct("mac.tail.TS.NET."));
    assert!(direct("100.64.0.1"));
    assert!(direct("100.127.255.255"));
    assert!(!direct("100.128.0.1"));
    assert!(!direct("mac.ts.net.example.org"));
    assert!(!direct("notts.net"));
}
use crate::model::{Entry, Kind};

#[test]
fn snapshot_progress_reports_only_received_bytes() {
    let body = vec![17; 96 * 1024];
    for total in [None, Some(body.len() as u64)] {
        let mut updates = vec![];
        assert_eq!(
            read_snapshot(body.as_slice(), total, |n, t| {
                assert_eq!(t, total);
                updates.push((n, Download::Receiving(n, t).percent()));
            })
            .unwrap(),
            body
        );
        assert_eq!(updates.first(), Some(&(0, total.map(|_| 0))));
        assert_eq!(updates.last(), Some(&(body.len(), total.map(|_| 100))));
        assert!(updates.len() > 2 && updates.windows(2).all(|w| w[0].0 < w[1].0));
    }
    let mut last = None;
    assert_eq!(
        read_snapshot(body.as_slice(), Some(2 * body.len() as u64), |n, t| last =
            Some(Download::Receiving(n, t))),
        Err(INCOMPLETE)
    );
    assert_eq!(last.unwrap().percent(), Some(50));
    assert_eq!(
        read_snapshot(&[][..], Some(MAX_SNAPSHOT as u64 + 1), |_, _| panic!()),
        Err(TOO_LARGE)
    );
    assert!(
        read_snapshot(
            std::io::repeat(0).take(MAX_SNAPSHOT as u64 + 1),
            None,
            |_, _| {}
        )
        .is_err()
    );
}

#[test]
fn download_failures_distinguish_access_timeout_and_server_errors() {
    assert!(check_download_status(200).is_ok());
    assert_ne!(check_download_status(403), check_download_status(404));
    assert_eq!(check_download_status(504), Err(TIMED_OUT));
    assert_ne!(check_download_status(429), check_download_status(503));
    assert_eq!(revision(None), Err(BAD_RESPONSE));
}

#[test]
fn bearer_credentials_only_go_to_an_explicit_https_slot() {
    let id = "b".repeat(32);
    let path = format!("/v1/vaults/{id}");
    for bad in [
        format!("http://localhost{path}"),
        format!("https://user@host{path}"),
        format!("https://host{path}?key=x"),
        format!("https://host{path}#token"),
        "https://host/v1/vaults/../".into(),
    ] {
        assert!(Remote::new(bad, "a".repeat(64)).is_err());
    }
    assert!(revision(Some("W/\"3\"")).is_err());
}

#[test]
#[ignore = "run just sync-e2e (temporary TLS server and CA)"]
fn two_devices_over_https() {
    let endpoint = std::env::var("UPASS_TEST_URL").unwrap();
    let mut remote =
        Remote::new(endpoint.clone(), std::env::var("UPASS_TEST_TOKEN").unwrap()).unwrap();
    let pem = std::fs::read(std::env::var_os("UPASS_TEST_CA").unwrap()).unwrap();
    let cert = ureq::tls::Certificate::from_pem(&pem).unwrap();
    remote.agent = Remote::agent(
        ureq::tls::TlsConfig::builder().root_certs([cert].into()),
        true,
    );
    let write = |s: &mut Session, head: Head| {
        let Step::Push(rev, bytes) = s.reconcile(&endpoint, head).unwrap() else {
            panic!("expected push")
        };
        let h = remote.push(rev, bytes).unwrap();
        s.remember(&endpoint, &h).unwrap();
        h
    };
    let a = tempfile::tempdir().unwrap();
    let b = tempfile::tempdir().unwrap();
    let pass = "temporary sync test password";
    let mut alice = Session::create(a.path(), pass).unwrap();
    let mut entry = Entry::blank(Kind::Login);
    let id = entry.id;
    entry.title = "fixture login".into();
    entry.secret = "never-on-server-fixture".into();
    alice.transact(|r| r.put(entry)).unwrap();
    let first = write(&mut alice, remote.get().unwrap());
    assert_eq!(first.info.delta.added, 1);
    assert!(first.info.modified.is_some());
    if std::env::var_os("UPASS_TEST_LEGACY_FIRST").is_some() {
        let head = remote
            .get_if_changed(Some(first.rev), |_, _| {})
            .unwrap()
            .expect("missing count requires authenticated snapshot");
        let Step::Done(info) = alice.reconcile(&endpoint, head).unwrap() else {
            panic!()
        };
        assert!(info.needs_count);
        assert_eq!(info.delta.total, 1);
        remote.backfill(info).unwrap();
        assert!(
            remote
                .get_if_changed(Some(first.rev), |_, _| {})
                .unwrap()
                .is_none()
        );
        let updated = remote.get().unwrap();
        assert_eq!(updated.rev, first.rev);
        assert_eq!(updated.info.modified, first.info.modified);
        assert!(!updated.info.needs_count);
    }
    super::pair::verify_pairing(&remote);
    let bob = Session::restore_bytes(b.path(), first.bytes.clone(), pass).unwrap();
    bob.remember(&endpoint, &first).unwrap();
    bob.save_pairing(&Pairing {
        automatic: false,
        endpoint: remote.endpoint.clone(),
        token: remote.token.clone(),
    })
    .unwrap();
    drop(bob);
    let mut bob = Session::unlock(b.path(), pass).unwrap();
    let pair = bob.load_pairing().unwrap().unwrap();
    let mut resumed = Remote::new(pair.endpoint, pair.token.to_string()).unwrap();
    resumed.agent = remote.agent.clone(); // trust the same temporary CA
    assert!(matches!(
        bob.reconcile(&endpoint, resumed.get().unwrap()).unwrap(),
        Step::Done(_)
    ));
    alice
        .transact(|r| {
            r.entries[0].secret = "alpha".into();
            Ok(())
        })
        .unwrap();
    bob.transact(|r| {
        r.entries[0].secret = "beta".into();
        let mut e = Entry::blank(Kind::Note);
        e.title = "offline note".into();
        r.put(e)
    })
    .unwrap();
    let Step::Push(stale, bytes) = bob.reconcile(&endpoint, remote.get().unwrap()).unwrap() else {
        panic!()
    };
    write(&mut alice, remote.get().unwrap());
    assert!(remote.push(stale, bytes).is_err());
    let Step::Merge(plan) = bob.reconcile(&endpoint, remote.get().unwrap()).unwrap() else {
        panic!("expected merge")
    };
    assert!(plan.descriptions(true)[0].contains("password"));
    assert!(plan.descriptions(false)[0].contains("密码"));
    assert!(bob.apply_merge(&endpoint, &plan, &[]).is_err());
    bob.apply_merge(&endpoint, &plan, &[true]).unwrap();
    assert_eq!(bob.data.get(id).unwrap().secret, "alpha");
    assert_eq!(bob.data.entries.len(), 2);
    assert!(b.path().join("before-hosted-sync.upass").is_file());
    write(&mut bob, remote.get().unwrap());
    let Step::Done(info) = alice.reconcile(&endpoint, remote.get().unwrap()).unwrap() else {
        panic!()
    };
    assert_eq!(
        (
            info.delta.added,
            info.delta.changed,
            info.delta.deleted,
            info.delta.total
        ),
        (1, 0, 0, 2)
    );
    assert!(info.modified.is_some() && !info.needs_count);
    assert_eq!(alice.data.entries.len(), 2);
    assert!(alice.reconcile(&endpoint, first).is_err()); // rollback
    let mut corrupt = remote.get().unwrap();
    corrupt.rev += 1;
    corrupt.bytes[51] ^= 1;
    assert!(alice.reconcile(&endpoint, corrupt).is_err());
    alice
        .rekey(pass, "new test password", "new test password")
        .unwrap();
    assert!(alice.reconcile(&endpoint, remote.get().unwrap()).is_err());
    drop(bob);
    assert_eq!(
        Session::unlock(b.path(), pass).unwrap().data.entries.len(),
        2
    );
}
