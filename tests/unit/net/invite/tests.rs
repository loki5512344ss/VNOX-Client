use super::{
    InviteFailure, bind, handle_invite_result, invite_ui_offered, normalize_code,
    parse_proof_envelope,
};
use crate::proto::v5::{
    self, BindInviteResult, Error, ErrorCode, ServerFrame, client_frame, server_frame,
};
use crate::proto::{framing, wire};
use crate::util::encoding::hex;

fn valid_code() -> String {
    "0123456789abcdef".repeat(2)
}

/// Build an account proof envelope that passes the local shape checks for `identity`.
fn proof_for(identity: &crate::crypto::identity::Identity) -> Vec<u8> {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs() as i64;
    let claims = serde_json::json!({
        "version": 1,
        "issuer": uuid::Uuid::new_v4().to_string(),
        "subject": uuid::Uuid::new_v4().to_string(),
        "public_key": identity.pubkey_hex,
        "issued_at": now,
        "expires_at": now + 600,
        "audience": "vnox-gateway",
    });
    serde_json::to_vec(&serde_json::json!({
        "claims": hex::encode(&serde_json::to_vec(&claims).unwrap()),
        "signature": "ab".repeat(64),
    }))
    .unwrap()
}

fn result_frame(request_id: u64, account_id: String, account_proof: Vec<u8>) -> ServerFrame {
    ServerFrame {
        request_id,
        body: Some(server_frame::Body::BindInviteResult(BindInviteResult {
            account_id,
            account_proof,
        })),
    }
}

fn error_frame(request_id: u64, code: ErrorCode, message: &str) -> ServerFrame {
    ServerFrame {
        request_id,
        body: Some(server_frame::Body::Error(Error {
            code: code as i32,
            message: message.into(),
            ..Default::default()
        })),
    }
}

#[test]
fn invite_code_validation_accepts_and_normalizes_hex() {
    assert_eq!(normalize_code(&valid_code()).unwrap(), valid_code());
    assert_eq!(
        normalize_code(&format!("  {}  ", valid_code().to_uppercase())).unwrap(),
        valid_code()
    );
}

#[test]
fn invite_code_validation_rejects_bad_input() {
    for bad in [
        "",
        "abcd",
        &"0".repeat(31),
        &"0".repeat(33),
        &"z".repeat(32),
        &format!("{}é", "0".repeat(31)),
    ] {
        assert!(normalize_code(bad).is_err(), "accepted {bad:?}");
    }
}

#[test]
fn invite_result_success_carries_account_and_proof() {
    let identity = crate::crypto::identity::generate("invite");
    let proof = proof_for(&identity);
    let frame = result_frame(7, uuid::Uuid::new_v4().to_string(), proof.clone());
    let outcome = handle_invite_result(&frame).unwrap().unwrap();
    assert_eq!(outcome.account_proof, proof);
    assert!(uuid::Uuid::parse_str(&outcome.account_id).is_ok());
}

#[test]
fn invite_result_error_is_classified_by_code_without_parsing_message() {
    let cases = [
        (
            ErrorCode::NotSupported,
            "whatever",
            InviteFailure::NotEnabled,
        ),
        (
            ErrorCode::InvalidRequest,
            "already used",
            InviteFailure::InvalidCode,
        ),
        (
            ErrorCode::Conflict,
            "not enabled or expired",
            InviteFailure::Used,
        ),
        (ErrorCode::NotFound, "invalid code", InviteFailure::Expired),
        (
            ErrorCode::RateLimited,
            "invalid",
            InviteFailure::RateLimited,
        ),
        (
            ErrorCode::Forbidden,
            "slow down",
            InviteFailure::Other("slow down".into()),
        ),
    ];
    for (code, message, expected) in cases {
        let frame = error_frame(7, code, message);
        assert_eq!(handle_invite_result(&frame).unwrap().unwrap_err(), expected);
    }
}

#[test]
fn invite_result_rejects_malformed_payloads() {
    let empty = ServerFrame {
        request_id: 1,
        body: None,
    };
    assert!(handle_invite_result(&empty).is_err());
    let wrong_body = ServerFrame {
        request_id: 1,
        body: Some(server_frame::Body::Pong(v5::Pong { timestamp: 0 })),
    };
    assert!(handle_invite_result(&wrong_body).is_err());
    let no_proof = result_frame(1, uuid::Uuid::new_v4().to_string(), b"not json".to_vec());
    assert!(handle_invite_result(&no_proof).is_err());
    let empty_account = result_frame(
        1,
        String::new(),
        proof_for(&crate::crypto::identity::generate("empty")),
    );
    assert!(handle_invite_result(&empty_account).is_err());
}

#[test]
fn proof_envelope_parsing_checks_shape() {
    let identity = crate::crypto::identity::generate("envelope");
    let envelope = parse_proof_envelope(&proof_for(&identity)).unwrap();
    assert_eq!(envelope.signature.len(), 128);
    assert!(parse_proof_envelope(&[]).is_err());
    assert!(parse_proof_envelope(b"{}").is_err());
    assert!(
        parse_proof_envelope(
            &serde_json::to_vec(&serde_json::json!({"claims": "zz", "signature": "ab"})).unwrap()
        )
        .is_err()
    );
}

#[tokio::test]
async fn bind_sends_invite_bind_first_and_accepts_result() {
    let identity = crate::crypto::identity::generate("bind");
    let proof = proof_for(&identity);
    let account_id = uuid::Uuid::new_v4().to_string();
    let account_id_for_server = account_id.clone();
    let proof_for_server = proof.clone();
    let (mut client, mut server) = tokio::io::duplex(4096);
    let server_identity = identity.clone();
    let server_task = tokio::spawn(async move {
        let frame = framing::read_client_frame(&mut server).await.unwrap();
        assert_ne!(frame.request_id, 0);
        let Some(client_frame::Body::BindInvite(request)) = frame.body else {
            panic!("expected BindInvite");
        };
        assert_eq!(request.code, valid_code());
        assert_eq!(
            request.device_public_key,
            server_identity.verifying_key().unwrap().to_bytes().to_vec()
        );
        framing::send_server_frame(
            &mut server,
            &result_frame(frame.request_id, account_id_for_server, proof_for_server),
        )
        .await
        .unwrap();
    });
    let mut seq = 0u32;
    let outcome = bind(
        &mut client,
        &identity,
        &valid_code().to_uppercase(),
        &mut seq,
    )
    .await
    .unwrap();
    server_task.await.unwrap();
    assert_eq!(outcome.account_id, account_id);
    assert_eq!(outcome.account_proof, proof);
}

#[tokio::test]
async fn bind_surfaces_rejection_as_classified_error() {
    let identity = crate::crypto::identity::generate("reject");
    let (mut client, mut server) = tokio::io::duplex(4096);
    let server_task = tokio::spawn(async move {
        let frame = framing::read_client_frame(&mut server).await.unwrap();
        framing::send_server_frame(
            &mut server,
            &error_frame(
                frame.request_id,
                ErrorCode::Conflict,
                "not enabled, unused, invalid",
            ),
        )
        .await
        .unwrap();
    });
    let mut seq = 0u32;
    let error = bind(&mut client, &identity, &valid_code(), &mut seq)
        .await
        .unwrap_err();
    server_task.await.unwrap();
    let rejected = error
        .downcast_ref::<super::InviteRejected>()
        .expect("classified rejection");
    assert_eq!(rejected.0, InviteFailure::Used);
}

#[tokio::test]
async fn bind_rejects_unexpected_reply_and_bad_code_without_sending() {
    let identity = crate::crypto::identity::generate("unexpected");
    let (mut client, mut server) = tokio::io::duplex(4096);
    let server_task = tokio::spawn(async move {
        let frame = framing::read_client_frame(&mut server).await.unwrap();
        framing::send_server_frame(
            &mut server,
            &ServerFrame {
                request_id: frame.request_id.wrapping_add(1),
                body: Some(server_frame::Body::Pong(v5::Pong { timestamp: 1 })),
            },
        )
        .await
        .unwrap();
    });
    let mut seq = 0u32;
    let error = bind(&mut client, &identity, &valid_code(), &mut seq)
        .await
        .unwrap_err();
    server_task.await.unwrap();
    assert!(error.to_string().contains("request_id mismatch"));
    assert!(bind(&mut client, &identity, "xyz", &mut seq).await.is_err());
}

#[test]
fn invite_ui_hidden_only_for_known_external_nodes() {
    // Mode not known yet (no session): the explicit invite option stays available.
    assert!(invite_ui_offered(false, false));
    assert!(invite_ui_offered(true, true));
    // External-mode node (Session without embedded_central): invite UI is not offered.
    assert!(!invite_ui_offered(true, false));
}

#[test]
fn session_and_client_features_carry_embedded_central_flag() {
    use crate::proto::payloads::SessionPayload;
    // Legacy session bytes without tag 10 decode as external mode.
    let legacy: SessionPayload = wire::decode(&[10, 1, b's', 18, 1, b't']).unwrap();
    assert!(!legacy.embedded_central);
    let mut embedded = legacy;
    embedded.embedded_central = true;
    let bytes = wire::encode(&embedded).unwrap();
    assert!(
        wire::decode::<SessionPayload>(&bytes)
            .unwrap()
            .embedded_central
    );
    // ClientFeatures tag 5 round-trips and defaults to false.
    let legacy_features: wire::ClientFeatures = wire::decode(&[]).unwrap();
    assert!(!legacy_features.embedded_central);
    let features = wire::ClientFeatures {
        embedded_central: true,
        ..Default::default()
    };
    let decoded: wire::ClientFeatures = wire::decode(&wire::encode(&features).unwrap()).unwrap();
    assert!(decoded.embedded_central);
    assert!(!decoded.forums);
}
