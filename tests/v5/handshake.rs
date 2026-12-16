use std::time::Duration;

use ed25519_dalek::{Signer, SigningKey, VerifyingKey};
use vnox_client::crypto::identity::{self, Identity};
use vnox_client::net::handshake;
use vnox_client::proto::framing;
use vnox_client::proto::v5::{
    self, Capability, ServerFrame, ServerHello, Session, client_frame, server_frame,
    transcript::{ClientAuthFields, ServerHelloFields, client_transcript, server_transcript},
};

fn proof_for(identity: &Identity) -> Vec<u8> {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs() as i64;
    let claims = serde_json::json!({
        "version": 1, "issuer": "87654321-4321-4321-8321-cba987654321",
        "subject": "12345678-1234-4234-8234-123456789abc",
        "public_key": identity.pubkey_hex, "audience": "vnox-gateway",
        "issued_at": now - 1, "expires_at": now + 599,
    });
    serde_json::to_vec(&serde_json::json!({
        "claims": vnox_client::util::encoding::hex::encode(
            &serde_json::to_vec(&claims).unwrap()
        ),
        "signature": "00".repeat(64),
    }))
    .unwrap()
}

fn signed_hello(key: &SigningKey, binding: &[u8; 32], capabilities: &[Capability]) -> ServerHello {
    let mut hello = ServerHello {
        protocol_min: 5,
        protocol_max: 5,
        capabilities: v5::codes::capability_numbers(capabilities),
        node_name: "test-node".into(),
        private_mode: true,
        server_pubkey: key.verifying_key().to_bytes().to_vec(),
        challenge: vec![7; 32],
        signature: Vec::new(),
    };
    let transcript = server_transcript(
        binding,
        &ServerHelloFields {
            protocol_min: hello.protocol_min,
            protocol_max: hello.protocol_max,
            capabilities,
            node_name: &hello.node_name,
            private_mode: hello.private_mode,
            server_pubkey: &hello.server_pubkey,
            challenge: &hello.challenge,
        },
    );
    hello.signature = key.sign(&transcript).to_bytes().to_vec();
    hello
}

#[tokio::test]
async fn client_signs_client_transcript_with_binding_and_trimmed_nickname() {
    let identity = identity::generate("  Alice  ");
    let server_key = SigningKey::generate(&mut rand::rng());
    let binding = [9u8; 32];
    let (mut client, mut server) = tokio::io::duplex(16384);
    let task = tokio::spawn(async move {
        let caps = [Capability::LiveProfiles, Capability::Forums];
        let hello = signed_hello(&server_key, &binding, &caps);
        framing::send_server_frame(
            &mut server,
            &ServerFrame {
                request_id: 0,
                body: Some(server_frame::Body::ServerHello(hello.clone())),
            },
        )
        .await
        .unwrap();
        let frame = framing::read_client_frame(&mut server).await.unwrap();
        assert!(frame.request_id > 0);
        let Some(client_frame::Body::ClientAuth(auth)) = frame.body else {
            panic!("expected ClientAuth");
        };
        assert_eq!(auth.protocol_version, 5);
        assert_eq!(auth.nickname, "Alice");
        assert_eq!(
            v5::codes::known_capabilities(&auth.capabilities),
            v5::codes::CLIENT_CAPABILITIES.to_vec()
        );
        let client_caps = v5::codes::known_capabilities(&auth.capabilities);
        let auth_fields = ClientAuthFields {
            protocol_version: auth.protocol_version,
            capabilities: &client_caps,
            client_pubkey: &auth.client_pubkey,
            nickname: &auth.nickname,
            account_proof: &auth.account_proof,
        };
        let transcript = client_transcript(
            &binding,
            &hello.server_pubkey,
            &hello.challenge,
            &hello.signature,
            &auth_fields,
        );
        let key =
            VerifyingKey::from_bytes(auth.client_pubkey.as_slice().try_into().unwrap()).unwrap();
        let signature = ed25519_dalek::Signature::from_slice(&auth.signature).unwrap();
        key.verify_strict(&transcript, &signature).unwrap();
        let other = client_transcript(
            &[8u8; 32],
            &hello.server_pubkey,
            &hello.challenge,
            &hello.signature,
            &auth_fields,
        );
        assert!(key.verify_strict(&other, &signature).is_err());
        let negotiated = v5::codes::negotiate(&hello.capabilities, &auth.capabilities);
        let session = Session {
            session_id: "session-1".into(),
            token: "token".into(),
            expires_at: 0,
            node_admin: false,
            capabilities: v5::codes::capability_numbers(&negotiated),
        };
        framing::send_server_frame(
            &mut server,
            &ServerFrame {
                request_id: frame.request_id,
                body: Some(server_frame::Body::Session(session)),
            },
        )
        .await
        .unwrap();
    });
    let mut seq = 0;
    let outcome = handshake::run_with_proof(
        &mut client,
        &identity,
        &mut seq,
        &binding,
        "h:7600",
        None,
        proof_for(&identity),
    )
    .await
    .unwrap();
    assert_eq!(seq, 1);
    assert_eq!(outcome.session_id, "session-1");
    assert!(outcome.live_profiles());
    assert!(outcome.forums());
    assert!(!outcome.node_settings());
    task.await.unwrap();
}

async fn rejected_hello(hello: ServerHello, binding: [u8; 32]) {
    let (mut client, mut server) = tokio::io::duplex(8192);
    let sender = tokio::spawn(async move {
        framing::send_server_frame(
            &mut server,
            &ServerFrame {
                request_id: 0,
                body: Some(server_frame::Body::ServerHello(hello.clone())),
            },
        )
        .await
        .unwrap();
        matches!(
            tokio::time::timeout(
                Duration::from_millis(150),
                framing::read_client_frame(&mut server),
            )
            .await,
            Ok(Ok(_))
        )
    });
    let mut seq = 0;
    let identity = identity::generate("reject");
    let error = handshake::run_with_proof(
        &mut client,
        &identity,
        &mut seq,
        &binding,
        "h:7600",
        None,
        proof_for(&identity),
    )
    .await
    .unwrap_err();
    assert!(error.to_string().contains("signature verification failed"));
    assert_eq!(seq, 0);
    drop(client);
    assert!(!sender.await.unwrap(), "no ClientAuth may be written");
}

#[tokio::test]
async fn modified_capability_list_fails_server_signature_verification() {
    let key = SigningKey::generate(&mut rand::rng());
    let binding = [5u8; 32];
    let mut hello = signed_hello(&key, &binding, &[Capability::Forums]);
    hello.capabilities.push(Capability::LivekitVoice as i32);
    rejected_hello(hello, binding).await;
}

#[tokio::test]
async fn wrong_server_signature_is_rejected_before_client_auth() {
    let key = SigningKey::generate(&mut rand::rng());
    let binding = [6u8; 32];
    let mut hello = signed_hello(&key, &binding, &[Capability::Forums]);
    hello.signature = vec![0u8; 64];
    rejected_hello(hello, binding).await;
}
