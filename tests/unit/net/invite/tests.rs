use super::{
    InviteFailure, bind, handle_invite_result, invite_ui_offered, normalize_code,
    parse_proof_envelope,
};
use crate::proto::payloads::{PID_INVITE_BIND, PID_INVITE_RESULT};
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

fn result_packet(outcome: wire::invite_result::Outcome) -> Vec<u8> {
    wire::encode(&wire::InviteResult {
        request_id: String::new(),
        outcome: Some(outcome),
    })
    .unwrap()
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
    let payload = result_packet(wire::invite_result::Outcome::Result(
        wire::InviteBindReply {
            account_id: uuid::Uuid::new_v4().to_string(),
            account_proof: proof.clone(),
        },
    ));
    let outcome = handle_invite_result(&payload).unwrap().unwrap();
    assert_eq!(outcome.account_proof, proof);
    assert!(uuid::Uuid::parse_str(&outcome.account_id).is_ok());
}

#[test]
fn invite_result_error_is_classified() {
    let cases = [
        (
            "embedded Central is not enabled on this node",
            InviteFailure::NotEnabled,
        ),
        ("invalid invite code", InviteFailure::InvalidCode),
        (
            "invite code is invalid, used or expired",
            InviteFailure::Expired,
        ),
        ("this code was already used", InviteFailure::Used),
        ("invite expired", InviteFailure::Expired),
        ("slow down", InviteFailure::Other("slow down".into())),
    ];
    for (message, expected) in cases {
        let payload = result_packet(wire::invite_result::Outcome::Error(wire::Phase1Error {
            code: 1,
            message: message.into(),
        }));
        assert_eq!(
            handle_invite_result(&payload).unwrap().unwrap_err(),
            expected
        );
    }
    let payload = result_packet(wire::invite_result::Outcome::Error(wire::Phase1Error {
        code: wire::Phase1ErrorCode::RateLimited as i32,
        message: String::new(),
    }));
    assert_eq!(
        handle_invite_result(&payload).unwrap().unwrap_err(),
        InviteFailure::RateLimited
    );
}

#[test]
fn invite_result_rejects_malformed_payloads() {
    assert!(handle_invite_result(&[0xff, 0x00, 0x13]).is_err());
    let empty = wire::encode(&wire::InviteResult {
        request_id: String::new(),
        outcome: None,
    })
    .unwrap();
    assert!(handle_invite_result(&empty).is_err());
    let no_proof = result_packet(wire::invite_result::Outcome::Result(
        wire::InviteBindReply {
            account_id: uuid::Uuid::new_v4().to_string(),
            account_proof: b"not json".to_vec(),
        },
    ));
    assert!(handle_invite_result(&no_proof).is_err());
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
    let reply = result_packet(wire::invite_result::Outcome::Result(
        wire::InviteBindReply {
            account_id: account_id.clone(),
            account_proof: proof.clone(),
        },
    ));
    let (mut client, mut server) = tokio::io::duplex(4096);
    let server_identity = identity.clone();
    let server_task = tokio::spawn(async move {
        let packet = framing::read(&mut server).await.unwrap();
        assert_eq!(packet.packet_id, PID_INVITE_BIND);
        let request: wire::InviteBind = wire::decode(&packet.payload).unwrap();
        assert_eq!(request.code, valid_code());
        assert_eq!(
            request.device_public_key,
            server_identity.verifying_key().unwrap().to_bytes().to_vec()
        );
        let mut seq = 0u32;
        framing::write(&mut server, PID_INVITE_RESULT, &mut seq, &reply)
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
    let reply = result_packet(wire::invite_result::Outcome::Error(wire::Phase1Error {
        code: 1,
        message: "this code was already used".into(),
    }));
    let (mut client, mut server) = tokio::io::duplex(4096);
    let server_task = tokio::spawn(async move {
        let _ = framing::read(&mut server).await.unwrap();
        let mut seq = 0u32;
        framing::write(&mut server, PID_INVITE_RESULT, &mut seq, &reply)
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
        let _ = framing::read(&mut server).await.unwrap();
        let mut seq = 0u32;
        framing::write(&mut server, 0x0003, &mut seq, &[10, 1, b's'])
            .await
            .unwrap();
    });
    let mut seq = 0u32;
    let error = bind(&mut client, &identity, &valid_code(), &mut seq)
        .await
        .unwrap_err();
    server_task.await.unwrap();
    assert!(error.to_string().contains("expected InviteResult"));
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
