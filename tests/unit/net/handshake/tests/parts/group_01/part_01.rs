use super::{Outcome, PROTOCOL_VERSION};
use crate::crypto::identity::Identity;
use crate::net::trust::TransportError;
use crate::proto::v5::{
    self, Capability, ClientAuth, ServerFrame, ServerHello, Session, client_frame,
    server_frame,
    transcript::{ClientAuthFields, ServerHelloFields, client_transcript, server_transcript},
};
use crate::{proto::framing, util::encoding::hex};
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
    super::exchange::run_inner(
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

/// Scripted gateway: sends a v5 ServerHello signed over `hello_binding` and returns the
/// ClientAuth it receives.
async fn fake_server(
    stream: tokio::io::DuplexStream,
    server_key: SigningKey,
    hello_binding: [u8; 32],
    send_session: bool,
) -> (ClientAuth, ServerHello) {
    fake_server_caps(
        stream,
        server_key,
        hello_binding,
        (PROTOCOL_VERSION, PROTOCOL_VERSION),
        Vec::from(v5::codes::CLIENT_CAPABILITIES),
        send_session,
    )
    .await
}

async fn fake_server_caps(
    mut stream: tokio::io::DuplexStream,
    server_key: SigningKey,
    hello_binding: [u8; 32],
    (protocol_min, protocol_max): (u32, u32),
    capabilities: Vec<Capability>,
    send_session: bool,
) -> (ClientAuth, ServerHello) {
    let mut hello = ServerHello {
        protocol_min,
        protocol_max,
        capabilities: v5::codes::capability_numbers(&capabilities),
        node_name: "fake".into(),
        private_mode: true,
        server_pubkey: server_key.verifying_key().to_bytes().to_vec(),
        challenge: vec![7; 32],
        signature: Vec::new(),
    };
    let transcript = server_transcript(
        &hello_binding,
        &ServerHelloFields {
            protocol_min,
            protocol_max,
            capabilities: &capabilities,
            node_name: &hello.node_name,
            private_mode: hello.private_mode,
            server_pubkey: &hello.server_pubkey,
            challenge: &hello.challenge,
        },
    );
    hello.signature = server_key.sign(&transcript).to_bytes().to_vec();
    framing::send_server_frame(
        &mut stream,
        &ServerFrame {
            request_id: 0,
            body: Some(server_frame::Body::ServerHello(hello.clone())),
        },
    )
    .await
    .unwrap();
    let Ok(frame) = framing::read_client_frame(&mut stream).await else {
        return (ClientAuth::default(), hello);
    };
    let Some(client_frame::Body::ClientAuth(auth)) = frame.body else {
        panic!("expected ClientAuth");
    };
    if send_session {
        let negotiated = v5::codes::negotiate(&hello.capabilities, &auth.capabilities);
        let session = Session {
            session_id: "session-1".into(),
            token: "token".into(),
            expires_at: 0,
            node_admin: false,
            capabilities: v5::codes::capability_numbers(&negotiated),
        };
        framing::send_server_frame(
            &mut stream,
            &ServerFrame {
                request_id: frame.request_id,
                body: Some(server_frame::Body::Session(session)),
            },
        )
        .await
        .unwrap();
    }
    let _ = stream.shutdown().await;
    (auth, hello)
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
