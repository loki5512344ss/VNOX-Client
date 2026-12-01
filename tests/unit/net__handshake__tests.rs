use super::{AuthPayload, HelloPayload, Identity, Outcome, PID_HELLO, PID_SESSION, SessionPayload, TransportError, client_auth_transcript, framing, run_inner, server_hello_transcript, wire};

use ed25519_dalek::{Signer, SigningKey};
use tokio::io::AsyncWriteExt;

async fn run_for_test(
    stream: &mut (impl tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin),
    identity: &Identity,
    seq: &mut u32,
    binding: &[u8],
    trust_key: &str,
    expected_identity: Option<&str>,
) -> Result<Outcome> {
    run_inner(
        stream,
        identity,
        seq,
        binding,
        trust_key,
        expected_identity,
        Some(b"test-account-proof".to_vec()),
    )
    .await
}

/// Scripted gateway: sends a HELLO signed over `hello_binding` and returns the AUTH it gets.
async fn fake_server(
    mut stream: tokio::io::DuplexStream,
    server_key: SigningKey,
    hello_binding: [u8; 32],
    version: &str,
    send_session: bool,
) -> (AuthPayload, Vec<u8>) {
    let mut hello = HelloPayload {
        lnex_version: version.into(),
        server_pubkey: server_key.verifying_key().to_bytes().to_vec(),
        challenge_nonce: vec![7; 32],
        node_name: "fake".into(),
        private_mode: true,
        server_signature: Vec::new(),
    };
    let unsigned = wire::encode(&hello).unwrap();
    hello.server_signature = server_key
        .sign(&server_hello_transcript(&hello_binding, &unsigned))
        .to_bytes()
        .to_vec();
    let signed = wire::encode(&hello).unwrap();
    let mut seq = 0;
    framing::write(&mut stream, PID_HELLO, &mut seq, &signed)
        .await
        .unwrap();
    let Ok(packet) = framing::read(&mut stream).await else {
        return (AuthPayload::default(), signed);
    };
    let auth: AuthPayload = wire::decode(&packet.payload).unwrap();
    if send_session {
        let session = SessionPayload {
            session_id: "session-1".into(),
            token: "token".into(),
            expires_at: 0,
            node_admin: false,
            live_profiles: false,
            node_settings: false,
            channel_structure: false,
            forums: false,
        };
        framing::write(
            &mut stream,
            PID_SESSION,
            &mut seq,
            &wire::encode(&session).unwrap(),
        )
        .await
        .unwrap();
    }
    let _ = stream.shutdown().await;
    (auth, signed)
}

fn identity() -> Identity {
    crate::identity::generate("handshake-test")
}

#[tokio::test]
async fn authenticated_handshake_returns_server_identity_and_binds_signature() {
    let server_key = SigningKey::generate(&mut rand::rng());
    let (mut client, server) = tokio::io::duplex(8192);
    let task = tokio::spawn(fake_server(server, server_key.clone(), [9; 32], "v4", true));
    let mut seq = 0;
    let outcome = run_for_test(&mut client, &identity(), &mut seq, &[9; 32], "h:7600", None)
        .await
        .unwrap();
    assert_eq!(outcome.session_id, "session-1");
    assert_eq!(
        outcome.server_identity,
        hex::encode(server_key.verifying_key().to_bytes())
    );
    // The AUTH signature is valid for this connection and invalid for any other one.
    let (auth, signed_hello) = task.await.unwrap();
    assert_eq!(auth.account_proof, b"test-account-proof");
    let client_public =
        ed25519_dalek::VerifyingKey::from_bytes(&auth.client_pubkey.clone().try_into().unwrap())
            .unwrap();
    let signature = ed25519_dalek::Signature::from_slice(&auth.signature).unwrap();
    let mut unsigned_auth = auth.clone();
    unsigned_auth.signature.clear();
    let unsigned = wire::encode(&unsigned_auth).unwrap();
    client_public
        .verify_strict(
            &client_auth_transcript(&[9; 32], &signed_hello, &unsigned),
            &signature,
        )
        .unwrap();
    assert!(
        client_public
            .verify_strict(
                &client_auth_transcript(&[8; 32], &signed_hello, &unsigned),
                &signature
            )
            .is_err(),
        "a signature made on one TLS connection must not verify on another"
    );
}

#[tokio::test]
async fn hello_relayed_from_another_tls_connection_is_rejected() {
    let server_key = SigningKey::generate(&mut rand::rng());
    let (mut client, server) = tokio::io::duplex(8192);
    // The relay forwards a HELLO signed for a different TLS session.
    tokio::spawn(fake_server(server, server_key, [1; 32], "v4", false));
    let mut seq = 0;
    let error = run_for_test(&mut client, &identity(), &mut seq, &[2; 32], "h:7600", None)
        .await
        .unwrap_err();
    assert!(error.to_string().contains("signature verification failed"));
    assert_eq!(seq, 0, "no AUTH may be sent to an unauthenticated peer");
}

#[tokio::test]
async fn changed_server_identity_is_blocked_before_auth() {
    let server_key = SigningKey::generate(&mut rand::rng());
    let (mut client, server) = tokio::io::duplex(8192);
    tokio::spawn(fake_server(server, server_key, [3; 32], "v4", false));
    let mut seq = 0;
    let error = run_for_test(
        &mut client,
        &identity(),
        &mut seq,
        &[3; 32],
        "h:7600",
        Some(&"00".repeat(32)),
    )
    .await
    .unwrap_err();
    assert!(matches!(
        error.downcast_ref::<TransportError>(),
        Some(TransportError::IdentityChanged { .. })
    ));
    assert_eq!(seq, 0);
}

#[tokio::test]
async fn old_protocol_version_gives_explicit_error() {
    let server_key = SigningKey::generate(&mut rand::rng());
    let (mut client, server) = tokio::io::duplex(8192);
    tokio::spawn(fake_server(server, server_key, [4; 32], "v2", false));
    let mut seq = 0;
    let error = run_for_test(&mut client, &identity(), &mut seq, &[4; 32], "h:7600", None)
        .await
        .unwrap_err();
    assert!(matches!(
        error.downcast_ref::<TransportError>(),
        Some(TransportError::ProtocolMismatch(m)) if m.contains("v2") && m.contains("v4")
    ));
}
#[tokio::test]
async fn empty_account_proof_is_rejected_before_auth() {
    let key = SigningKey::generate(&mut rand::rng());
    let (mut client, server) = tokio::io::duplex(8192);
    let task = tokio::spawn(fake_server(server, key, [9; 32], "v4", false));
    let mut seq = 0;
    let error = run_inner(
        &mut client,
        &identity(),
        &mut seq,
        &[9; 32],
        "h:7600",
        None,
        Some(Vec::new()),
    )
    .await
    .unwrap_err();
    assert!(
        error
            .to_string()
            .contains("Central account sign-in required")
    );
    assert_eq!(seq, 0);
    drop(client);
    task.await.unwrap();
}
use super::Result;
