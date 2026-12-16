#[tokio::test]
async fn authenticated_handshake_returns_server_identity_and_binds_signature() {
    let server_key = SigningKey::generate(&mut rand::rng());
    let (mut client, server) = tokio::io::duplex(8192);
    let task = tokio::spawn(fake_server(server, server_key.clone(), [9; 32], true));
    let mut seq = 0;
    let identity = identity();
    let outcome = run_for_test(&mut client, &identity, &mut seq, &[9; 32], "h:7600", None)
        .await
        .unwrap();
    assert_eq!(outcome.session_id, "session-1");
    assert_eq!(
        outcome.server_identity,
        hex::encode(&server_key.verifying_key().to_bytes())
    );
    let (auth, hello) = task.await.unwrap();
    assert_eq!(seq, 1, "ClientAuth consumed request_id 1");
    super::validate_supplied_proof(&identity, &auth.account_proof).unwrap();
    let client_public =
        ed25519_dalek::VerifyingKey::from_bytes(&auth.client_pubkey.clone().try_into().unwrap())
            .unwrap();
    let signature = ed25519_dalek::Signature::from_slice(&auth.signature).unwrap();
    let capabilities = v5::codes::known_capabilities(&auth.capabilities);
    let fields = ClientAuthFields {
        protocol_version: auth.protocol_version,
        capabilities: &capabilities,
        client_pubkey: &auth.client_pubkey,
        nickname: &auth.nickname,
        account_proof: &auth.account_proof,
    };
    client_public
        .verify_strict(
            &client_transcript(
                &[9; 32],
                &hello.server_pubkey,
                &hello.challenge,
                &hello.signature,
                &fields,
            ),
            &signature,
        )
        .unwrap();
    assert!(
        client_public
            .verify_strict(
                &client_transcript(
                    &[8; 32],
                    &hello.server_pubkey,
                    &hello.challenge,
                    &hello.signature,
                    &fields,
                ),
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
    // The relay forwards a ServerHello signed for a different TLS session.
    tokio::spawn(fake_server(server, server_key, [1; 32], false));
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
    tokio::spawn(fake_server(server, server_key, [3; 32], false));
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
    tokio::spawn(fake_server_caps(
        server,
        server_key,
        [4; 32],
        (2, 2),
        Vec::new(),
        false,
    ));
    let mut seq = 0;
    let error = run_for_test(&mut client, &identity(), &mut seq, &[4; 32], "h:7600", None)
        .await
        .unwrap_err();
    assert!(matches!(
        error.downcast_ref::<TransportError>(),
        Some(TransportError::ProtocolMismatch(m))
            if m.contains("2..=2") && m.contains("update the client or the server")
    ));
}
#[tokio::test]
async fn empty_account_proof_is_rejected_before_auth() {
    let key = SigningKey::generate(&mut rand::rng());
    let (mut client, server) = tokio::io::duplex(8192);
    let task = tokio::spawn(fake_server(server, key, [9; 32], false));
    let mut seq = 0;
    let error = super::exchange::run_inner(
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
            .downcast_ref::<crate::net::account::SignInRequired>()
            .is_some()
    );
    assert_eq!(seq, 0);
    drop(client);
    task.await.unwrap();
}
use anyhow::Result;
