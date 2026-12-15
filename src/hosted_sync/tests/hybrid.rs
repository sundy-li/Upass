use super::Remote;
use rustls::{
    ServerConfig, ServerConnection,
    crypto::aws_lc_rs,
    pki_types::{CertificateDer, PrivateKeyDer, pem::PemObject},
};
use std::{
    io::{Read, Write},
    net::TcpListener,
    process::Command,
    time::Duration,
};

#[test]
#[ignore = "requires OpenSSL 3.5+ for ephemeral ML-DSA test certificates"]
fn hybrid_tls() {
    for algorithm in ["ED25519", "ML-DSA-65"] {
        let dir = tempfile::tempdir().unwrap();
        let key = dir.path().join("key.pem");
        let cert = dir.path().join("cert.pem");
        assert!(
            Command::new("openssl")
                .current_dir(dir.path())
                .args([
                    "req",
                    "-x509",
                    "-newkey",
                    algorithm,
                    "-nodes",
                    "-days",
                    "1",
                    "-subj",
                    "/CN=localhost",
                    "-addext",
                    "subjectAltName=IP:127.0.0.1",
                    "-addext",
                    "basicConstraints=critical,CA:FALSE",
                    "-out",
                    "cert.pem",
                    "-keyout",
                    "key.pem"
                ])
                .status()
                .unwrap()
                .success()
        );
        for (group, trusted, expected) in [
            (aws_lc_rs::kx_group::X25519MLKEM768, true, true),
            (aws_lc_rs::kx_group::X25519, true, false),
            (aws_lc_rs::kx_group::X25519MLKEM768, false, false),
        ] {
            let mut provider = aws_lc_rs::default_provider();
            provider.kx_groups = vec![group];
            let config = ServerConfig::builder_with_provider(provider.into())
                .with_protocol_versions(&[&rustls::version::TLS13])
                .unwrap()
                .with_no_client_auth()
                .with_single_cert(
                    vec![CertificateDer::from_pem_file(&cert).unwrap()],
                    PrivateKeyDer::from_pem_file(&key).unwrap(),
                )
                .unwrap();
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            let endpoint = format!("https://{}/", listener.local_addr().unwrap());
            let server = std::thread::spawn(move || -> std::io::Result<()> {
                let (mut sock, _) = listener.accept()?;
                sock.set_read_timeout(Some(Duration::from_secs(5)))?;
                let mut conn = ServerConnection::new(config.into()).unwrap();
                let mut stream = rustls::Stream::new(&mut conn, &mut sock);
                stream.read_exact(&mut [0; 1])?;
                stream.write_all(
                    b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                )?;
                stream.flush()
            });
            let mut tls = ureq::tls::TlsConfig::builder();
            let pem = std::fs::read(&cert).unwrap();
            if trusted {
                tls = tls.root_certs([ureq::tls::Certificate::from_pem(&pem).unwrap()].into());
            }
            let result = Remote::agent(tls, true).get(endpoint.as_str()).call();
            let expected =
                expected && (!cfg!(feature = "pq-signatures") || algorithm == "ML-DSA-65");
            assert_eq!(result.is_ok(), expected, "{algorithm}: {result:?}");
            assert_eq!(server.join().unwrap().is_ok(), expected);
        }
    }
}
