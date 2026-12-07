use super::{ALPN, BINDING_LEN, Connected, EXPORTER_LABEL, connect_with_peer};
use crate::net::trust::{TransportError, TrustStore, spki_fingerprint};
use std::sync::Arc;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

struct TestServer {
    port: u16,
    fingerprint: String,
    /// Application bytes received per connection, and the server side exporter value.
    received: tokio::sync::mpsc::UnboundedReceiver<(Vec<u8>, Option<[u8; BINDING_LEN]>)>,
    task: tokio::task::JoinHandle<()>,
}
impl Drop for TestServer {
    fn drop(&mut self) {
        self.task.abort();
    }
}

async fn serve(versions: &[&'static rustls::SupportedProtocolVersion], alpn: bool) -> TestServer {
    let certified = rcgen::generate_simple_self_signed(vec!["localhost".to_string()]).unwrap();
    let fingerprint = spki_fingerprint(certified.cert.der().as_ref()).unwrap();
    let key =
        rustls::pki_types::PrivateKeyDer::try_from(certified.signing_key.serialize_der()).unwrap();
    #[allow(
        deprecated,
        reason = "preserve existing ring backend; review provider migration separately"
    )]
    let mut config = rustls::ServerConfig::builder_with_provider(Arc::new(
        rustls::crypto::ring::default_provider(),
    ))
    .with_protocol_versions(versions)
    .unwrap()
    .with_no_client_auth()
    .with_single_cert(vec![certified.cert.der().clone()], key)
    .unwrap();
    if alpn {
        config.alpn_protocols = vec![ALPN.to_vec()];
    }
    let acceptor = tokio_rustls::TlsAcceptor::from(Arc::new(config));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let (sender, received) = tokio::sync::mpsc::unbounded_channel();
    let task = tokio::spawn(async move {
        loop {
            let Ok((tcp, _)) = listener.accept().await else {
                return;
            };
            let acceptor = acceptor.clone();
            let sender = sender.clone();
            tokio::spawn(async move {
                let Ok(mut tls) = acceptor.accept(tcp).await else {
                    return;
                };
                let binding = tls
                    .get_ref()
                    .1
                    .export_keying_material([0u8; BINDING_LEN], EXPORTER_LABEL, None)
                    .ok();
                let mut data = Vec::new();
                let _ = tls.read_to_end(&mut data).await;
                let _ = sender.send((data, binding));
            });
        }
    });
    TestServer {
        port,
        fingerprint,
        received,
        task,
    }
}

fn error_of(result: Result<Connected>) -> TransportError {
    match result {
        Ok(_) => panic!("connection must not succeed"),
        Err(error) => error
            .downcast_ref::<TransportError>()
            .cloned()
            .unwrap_or_else(|| panic!("not a transport error: {error:#}")),
    }
}

async fn quiet(server: &mut TestServer) -> bool {
    // A rejected connection must not have carried a single application byte.
    match tokio::time::timeout(
        std::time::Duration::from_millis(300),
        server.received.recv(),
    )
    .await
    {
        Ok(Some((data, _))) => data.is_empty(),
        _ => true,
    }
}

#[tokio::test]
async fn unknown_self_signed_server_needs_confirmation_and_receives_nothing() {
    let mut server = serve(&[&rustls::version::TLS13], true).await;
    let trust = TrustStore::in_memory();
    let address = format!("127.0.0.1:{}", server.port);
    let error = error_of(connect_with_peer(&address, &trust).await);
    assert_eq!(
        error,
        TransportError::UntrustedServer {
            address: address.clone(),
            fingerprint: server.fingerprint.clone()
        }
    );
    assert!(trust.get(&address).is_none(), "no implicit trust");
    assert!(quiet(&mut server).await);
}

#[tokio::test]
async fn pinned_fingerprint_connects_and_shares_the_channel_binding() {
    let mut server = serve(&[&rustls::version::TLS13], true).await;
    let trust = TrustStore::in_memory();
    let key = format!("127.0.0.1:{}", server.port);
    trust.pin(&key, &server.fingerprint).unwrap();
    // The lnex:// and lnexs:// schemes are both TLS and map to the same record.
    let mut connected = connect_with_peer(&format!("lnex://{key}"), &trust)
        .await
        .unwrap();
    connected.stream.write_all(b"hello").await.unwrap();
    connected.stream.shutdown().await.unwrap();
    let (data, server_binding) = server.received.recv().await.unwrap();
    assert_eq!(data, b"hello");
    assert_eq!(server_binding, Some(connected.binding));
    assert_ne!(connected.binding, [0u8; BINDING_LEN]);
}

#[tokio::test]
async fn changed_fingerprint_is_rejected_without_application_data() {
    let mut server = serve(&[&rustls::version::TLS13], true).await;
    let trust = TrustStore::in_memory();
    let key = format!("127.0.0.1:{}", server.port);
    let trusted_before = "ab".repeat(32);
    trust.pin(&key, &trusted_before).unwrap();
    let error = error_of(connect_with_peer(&key, &trust).await);
    assert_eq!(
        error,
        TransportError::FingerprintChanged {
            address: key.clone(),
            expected: trusted_before.clone(),
            actual: server.fingerprint.clone(),
        }
    );
    assert!(error.trust_problem().is_some());
    assert_eq!(
        trust.get(&key).unwrap().spki_sha256.as_deref(),
        Some(trusted_before.as_str()),
        "the stored pin is never replaced automatically"
    );
    assert!(quiet(&mut server).await);
}

#[tokio::test]
async fn public_ca_trust_never_degrades_to_trust_on_first_use() {
    let mut server = serve(&[&rustls::version::TLS13], true).await;
    let trust = TrustStore::in_memory();
    let key = format!("127.0.0.1:{}", server.port);
    trust.trust_public_ca(&key).unwrap();
    let error = error_of(connect_with_peer(&key, &trust).await);
    assert!(matches!(error, TransportError::CertificateInvalid { .. }));
    assert!(error.trust_problem().is_none());
    assert!(quiet(&mut server).await);
}

#[tokio::test]
async fn tls12_only_server_is_rejected_with_a_clear_error() {
    let server = serve(&[&rustls::version::TLS12], true).await;
    let trust = TrustStore::in_memory();
    trust
        .pin(&format!("127.0.0.1:{}", server.port), &server.fingerprint)
        .unwrap();
    let error = error_of(connect_with_peer(&format!("127.0.0.1:{}", server.port), &trust).await);
    assert!(matches!(&error, TransportError::ProtocolMismatch(m) if m.contains("TLS 1.3")));
}

#[tokio::test]
async fn server_without_lnex_alpn_is_rejected() {
    let server = serve(&[&rustls::version::TLS13], false).await;
    let trust = TrustStore::in_memory();
    let key = format!("127.0.0.1:{}", server.port);
    trust.pin(&key, &server.fingerprint).unwrap();
    let error = error_of(connect_with_peer(&key, &trust).await);
    assert!(matches!(error, TransportError::ProtocolMismatch(_)));
}

#[tokio::test]
async fn old_plaintext_v2_server_is_reported_and_never_retried() {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let task = tokio::spawn(async move {
        let (mut stream, _) = listener.accept().await.unwrap();
        // An LNEx v2 gateway speaks first: HELLO frame header (id 0x0001).
        stream
            .write_all(&[0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 4, 1, 2, 3, 4])
            .await
            .unwrap();
        let first = stream.read_u8().await.unwrap();
        assert_eq!(
            first, 22,
            "the client must start a TLS handshake, never LNEx plaintext"
        );
        drop(stream);
        assert!(
            tokio::time::timeout(std::time::Duration::from_millis(100), listener.accept())
                .await
                .is_err(),
            "no downgrade reconnect after a failed TLS handshake"
        );
    });
    let trust = TrustStore::in_memory();
    let error = error_of(connect_with_peer(&format!("lnexs://{address}"), &trust).await);
    assert!(matches!(&error, TransportError::ProtocolMismatch(m) if m.contains("TLS 1.3")));
    task.await.unwrap();
}
use anyhow::Result;
