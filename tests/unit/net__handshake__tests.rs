use super::{
    Outcome, client_auth_transcript, server_hello_transcript,
};
use crate::crypto::identity::Identity;
use crate::proto::{framing, payloads::{AuthPayload, HelloPayload, PID_HELLO, PID_SESSION, SessionPayload}, wire};
use crate::net::trust::TransportError;
use super::exchange::run_inner;
use crate::util::encoding::hex;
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
        Some(provided_proof(identity, 0)),
    )
    .await
}

/// Scripted gateway: sends a HELLO signed over `hello_binding` and returns the AUTH it gets.
async fn fake_server(
    stream: tokio::io::DuplexStream,
    server_key: SigningKey,
    hello_binding: [u8; 32],
    version: &str,
    send_session: bool,
) -> (AuthPayload, Vec<u8>) {
    fake_server_phase1(
        stream,
        server_key,
        hello_binding,
        version,
        send_session,
        false,
    )
    .await
}

async fn fake_server_phase1(
    mut stream: tokio::io::DuplexStream,
    server_key: SigningKey,
    hello_binding: [u8; 32],
    version: &str,
    send_session: bool,
    lnex_phase1: bool,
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
            lnex_phase1,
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
    crate::crypto::identity::generate("handshake-test")
}

fn provided_proof(identity: &Identity, shift: i64) -> Vec<u8> {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs() as i64;
    let claims = serde_json::json!({
        "version": 1, "issuer": "87654321-4321-4321-8321-cba987654321",
        "subject": "12345678-1234-4234-8234-123456789abc",
        "public_key": identity.pubkey_hex, "audience": "vnox-gateway",
        "issued_at": now + shift - 1, "expires_at": now + shift + 599,
    });
    serde_json::to_vec(&serde_json::json!({
        "claims": hex::encode(&serde_json::to_vec(&claims).unwrap()), "signature": "00".repeat(64)
    }))
    .unwrap()
}

fn proof_with_claims(envelope: &serde_json::Value, claims: &str) -> Vec<u8> {
    let mut envelope = envelope.clone();
    envelope["claims"] = serde_json::json!(hex::encode(claims.as_bytes()));
    serde_json::to_vec(&envelope).unwrap()
}

fn malformed_supplied_shapes(identity: &Identity) -> Vec<(String, Vec<u8>)> {
    let proof = provided_proof(identity, 0);
    let envelope: serde_json::Value = serde_json::from_slice(&proof).unwrap();
    let claims_bytes = hex::decode(envelope["claims"].as_str().unwrap()).unwrap();
    let claims: serde_json::Value = serde_json::from_slice(&claims_bytes).unwrap();
    let raw_envelope = String::from_utf8(proof).unwrap();
    let raw_claims = String::from_utf8(claims_bytes).unwrap();
    let append_field = |object: &str, field: &str| {
        format!("{},{}{}", object.strip_suffix('}').unwrap(), field, "}")
    };
    let mut cases = vec![
        (
            "unknown envelope field".into(),
            append_field(&raw_envelope, "\"extra\":true").into_bytes(),
        ),
        (
            "unknown claim field".into(),
            proof_with_claims(&envelope, &append_field(&raw_claims, "\"extra\":true")),
        ),
    ];
    for field in ["claims", "signature"] {
        let duplicate = format!(
            "{}:{}",
            serde_json::to_string(field).unwrap(),
            envelope[field]
        );
        cases.push((
            format!("duplicate envelope {field}"),
            append_field(&raw_envelope, &duplicate).into_bytes(),
        ));
        let mut missing = envelope.clone();
        missing.as_object_mut().unwrap().remove(field);
        cases.push((
            format!("missing envelope {field}"),
            serde_json::to_vec(&missing).unwrap(),
        ));
    }
    for (field, value) in claims.as_object().unwrap() {
        let duplicate = format!("{}:{value}", serde_json::to_string(field).unwrap());
        cases.push((
            format!("duplicate claim {field}"),
            proof_with_claims(&envelope, &append_field(&raw_claims, &duplicate)),
        ));
        let mut missing = claims.clone();
        missing.as_object_mut().unwrap().remove(field);
        cases.push((
            format!("missing claim {field}"),
            proof_with_claims(&envelope, &missing.to_string()),
        ));
    }
    for field in ["display_name", "avatar_url"] {
        for value in [
            serde_json::json!(42),
            serde_json::json!(true),
            serde_json::json!([]),
            serde_json::json!({}),
        ] {
            let mut wrong = claims.clone();
            wrong[field] = value.clone();
            cases.push((
                format!("wrong optional type {field}={value}"),
                proof_with_claims(&envelope, &wrong.to_string()),
            ));
        }
        for value in ["null", "\"valid\""] {
            let duplicate = format!("\"{field}\":{value},\"{field}\":\"valid\"");
            cases.push((
                format!("duplicate optional {field} starting {value}"),
                proof_with_claims(&envelope, &append_field(&raw_claims, &duplicate)),
            ));
        }
    }
    cases
}

#[test]
fn supplied_shape_rejects_gateway_incompatible_json() {
    let identity = identity();
    let cases = malformed_supplied_shapes(&identity);
    println!("Checking {} malformed supplied-proof shapes", cases.len());
    for (case, proof) in cases {
        let error = super::validate_supplied_proof(&identity, &proof).expect_err(&case);
        assert!(
            error
                .downcast_ref::<crate::net::account::SignInRequired>()
                .is_some(),
            "{case}"
        );
    }
}

#[tokio::test]
async fn supplied_shape_rejection_preserves_sequence_and_writes_nothing() {
    let identity = identity();
    for (case, proof) in malformed_supplied_shapes(&identity) {
        let (mut client, mut peer) = tokio::io::duplex(8192);
        let mut seq = 37;
        let result = tokio::time::timeout(
            std::time::Duration::from_millis(100),
            super::run_with_proof(
                &mut client,
                &identity,
                &mut seq,
                &[9; 32],
                "h:7600",
                None,
                proof,
            ),
        )
        .await
        .expect(&case);
        assert!(
            result
                .unwrap_err()
                .downcast_ref::<crate::net::account::SignInRequired>()
                .is_some(),
            "{case}"
        );
        assert_eq!(seq, 37, "{case}");
        drop(client);
        let mut bytes = Vec::new();
        tokio::io::AsyncReadExt::read_to_end(&mut peer, &mut bytes)
            .await
            .unwrap();
        assert!(bytes.is_empty(), "{case}");
    }
}

#[tokio::test]
async fn supplied_shape_rejection_requires_account_without_tcp_or_retry() {
    let identity = identity();
    for (case, proof) in malformed_supplied_shapes(&identity) {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let handle = crate::net::spawn_with_admission(
            identity.clone(),
            crate::net::trust::TrustStore::in_memory(),
            proof,
        );
        handle
            .send(crate::proto::types::NetCommand::Connect {
                address: listener.local_addr().unwrap().to_string(),
                auto_reconnect: true,
            })
            .await;
        tokio::time::timeout(std::time::Duration::from_secs(2), async {
            let mut account_required = false;
            loop {
                if let Some(event) = handle.try_recv() {
                    match event {
                        crate::proto::types::NetEvent::AccountRequired => account_required = true,
                        crate::proto::types::NetEvent::Disconnected { will_retry, .. } => {
                            assert!(account_required, "{case}");
                            assert!(!will_retry, "{case}");
                            break;
                        }
                        event => panic!("{case}: unexpected event {event:?}"),
                    }
                }
                tokio::task::yield_now().await;
            }
        })
        .await
        .expect(&case);
        assert!(
            tokio::time::timeout(std::time::Duration::from_millis(10), listener.accept())
                .await
                .is_err(),
            "{case}"
        );
        assert!(
            handle.try_recv().is_none(),
            "{case}: unexpected retry event"
        );
    }
}

#[tokio::test]
async fn supplied_shape_optional_metadata_preserves_raw_auth_bytes() {
    let identity = identity();
    let envelope: serde_json::Value =
        serde_json::from_slice(&provided_proof(&identity, 0)).unwrap();
    let claims: serde_json::Value =
        serde_json::from_slice(&hex::decode(envelope["claims"].as_str().unwrap()).unwrap())
            .unwrap();
    for metadata in [
        serde_json::json!({}),
        serde_json::json!({"display_name": null, "avatar_url": null}),
        serde_json::json!({"display_name": "Example", "avatar_url": "/v1/avatars/example"}),
    ] {
        let mut claims = claims.clone();
        claims
            .as_object_mut()
            .unwrap()
            .extend(metadata.as_object().unwrap().clone());
        let raw_claims = serde_json::to_string_pretty(&claims).unwrap();
        let proof = proof_with_claims(&envelope, &raw_claims);
        let proof = format!(" \n{}\n ", String::from_utf8(proof).unwrap()).into_bytes();
        super::validate_supplied_proof(&identity, &proof).unwrap();
        let (mut client, server) = tokio::io::duplex(8192);
        let server = tokio::spawn(fake_server(
            server,
            SigningKey::generate(&mut rand::rng()),
            [9; 32],
            "v4",
            true,
        ));
        super::run_with_proof(
            &mut client,
            &identity,
            &mut 0,
            &[9; 32],
            "h:7600",
            None,
            proof.clone(),
        )
        .await
        .unwrap();
        assert_eq!(server.await.unwrap().0.account_proof, proof);
    }
}

#[test]
fn supplied_shape_accepts_optional_metadata() {
    let identity = identity();
    let envelope: serde_json::Value =
        serde_json::from_slice(&provided_proof(&identity, 0)).unwrap();
    let claims: serde_json::Value =
        serde_json::from_slice(&hex::decode(envelope["claims"].as_str().unwrap()).unwrap())
            .unwrap();
    for metadata in [
        serde_json::json!({}),
        serde_json::json!({"display_name": null, "avatar_url": null}),
        serde_json::json!({"display_name": "Example", "avatar_url": "/v1/avatars/example"}),
    ] {
        let mut claims = claims.clone();
        claims
            .as_object_mut()
            .unwrap()
            .extend(metadata.as_object().unwrap().clone());
        let proof = proof_with_claims(&envelope, &serde_json::to_string_pretty(&claims).unwrap());
        super::validate_supplied_proof(&identity, &proof).unwrap();
    }
}

#[tokio::test]
async fn explicit_proof_reaches_auth_unchanged_without_central_refresh() {
    let identity = identity();
    let proof = provided_proof(&identity, 0);
    let key = SigningKey::generate(&mut rand::rng());
    let (mut client, server) = tokio::io::duplex(8192);
    let server = tokio::spawn(fake_server(server, key, [9; 32], "v4", true));
    super::run_with_proof(
        &mut client,
        &identity,
        &mut 0,
        &[9; 32],
        "h:7600",
        None,
        proof.clone(),
    )
    .await
    .unwrap();
    assert_eq!(server.await.unwrap().0.account_proof, proof);
}

#[tokio::test]
async fn invalid_supplied_proofs_fail_before_auth_and_stop_retries() {
    let identity = identity();
    let mut mismatch = identity.clone();
    mismatch.pubkey_hex = crate::crypto::identity::generate("different-key").pubkey_hex;
    let mut proofs = vec![
        Vec::new(),
        b"garbage".to_vec(),
        vec![0; 8193],
        provided_proof(&identity, -601),
        provided_proof(&identity, 60),
        provided_proof(&crate::crypto::identity::generate("other"), 0),
    ];
    let mut value: serde_json::Value =
        serde_json::from_slice(&provided_proof(&identity, 0)).unwrap();
    let mut claims: serde_json::Value =
        serde_json::from_slice(&hex::decode(value["claims"].as_str().unwrap()).unwrap()).unwrap();
    for (key, invalid) in [
        ("audience", serde_json::json!("other")),
        ("version", serde_json::json!(2)),
        ("subject", serde_json::json!(uuid::Uuid::nil().to_string())),
        ("expires_at", serde_json::json!(i64::MAX)),
    ] {
        let mut bad = claims.clone();
        bad[key] = invalid;
        value["claims"] = serde_json::json!(hex::encode(&serde_json::to_vec(&bad).unwrap()));
        proofs.push(serde_json::to_vec(&value).unwrap());
    }
    claims["public_key"] = serde_json::json!(mismatch.pubkey_hex);
    value["claims"] = serde_json::json!(hex::encode(&serde_json::to_vec(&claims).unwrap()));
    let invalid_key = serde_json::to_vec(&value).unwrap();
    for (identity, proof) in proofs
        .into_iter()
        .map(|proof| (&identity, proof))
        .chain(std::iter::once((&mismatch, invalid_key)))
    {
        let (mut client, mut peer) = tokio::io::duplex(8192);
        let mut seq = 0;
        let error = tokio::time::timeout(
            std::time::Duration::from_secs(1),
            super::run_with_proof(
                &mut client,
                identity,
                &mut seq,
                &[9; 32],
                "h:7600",
                None,
                proof,
            ),
        )
        .await
        .unwrap()
        .unwrap_err();
        assert!(
            error
                .downcast_ref::<crate::net::account::SignInRequired>()
                .is_some()
        );
        assert_eq!(seq, 0);
        drop(client);
        let mut bytes = Vec::new();
        tokio::io::AsyncReadExt::read_to_end(&mut peer, &mut bytes)
            .await
            .unwrap();
        assert!(bytes.is_empty());
    }
}

#[tokio::test]
async fn phase1_negotiation_requires_server_advertisement() {
    for supported in [false, true] {
        let key = SigningKey::generate(&mut rand::rng());
        let (mut client, server) = tokio::io::duplex(8192);
        let server = tokio::spawn(fake_server_phase1(
            server, key, [9; 32], "v4", true, supported,
        ));
        let outcome = run_for_test(&mut client, &identity(), &mut 0, &[9; 32], "h:7600", None)
            .await
            .unwrap();
        assert_eq!(outcome.lnex_phase1, supported);
        assert_eq!(
            outcome
                .client_features()
                .map(|features| features.lnex_phase1),
            supported.then_some(true)
        );
        let mut outcome = outcome;
        outcome.node_settings = true;
        outcome.channel_structure = true;
        outcome.forums = true;
        let features = outcome.client_features().unwrap();
        assert!(features.node_settings && features.channel_structure && features.forums);
        assert_eq!(features.lnex_phase1, supported);
        server.await.unwrap();
    }
}

#[tokio::test]
async fn authenticated_handshake_returns_server_identity_and_binds_signature() {
    let server_key = SigningKey::generate(&mut rand::rng());
    let (mut client, server) = tokio::io::duplex(8192);
    let task = tokio::spawn(fake_server(server, server_key.clone(), [9; 32], "v4", true));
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
    // The AUTH signature is valid for this connection and invalid for any other one.
    let (auth, signed_hello) = task.await.unwrap();
    super::validate_supplied_proof(&identity, &auth.account_proof).unwrap();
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
            .downcast_ref::<crate::net::account::SignInRequired>()
            .is_some()
    );
    assert_eq!(seq, 0);
    drop(client);
    task.await.unwrap();
}
use anyhow::Result;
