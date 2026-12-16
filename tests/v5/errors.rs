use vnox_client::crypto::identity::{self, Identity};
use vnox_client::net::handshake;
use vnox_client::proto::v5::{self, Error, ErrorCode, ServerFrame, server_frame};
use vnox_client::proto::{error as v5_error, framing, wire};

#[tokio::test]
async fn unsupported_version_error_shows_update_and_range() {
    let identity = identity::generate("errors");
    let (mut client, mut server) = tokio::io::duplex(4096);
    let sender = tokio::spawn(async move {
        framing::send_server_frame(
            &mut server,
            &ServerFrame {
                request_id: 0,
                body: Some(server_frame::Body::Error(Error {
                    code: ErrorCode::UnsupportedVersion as i32,
                    message: "raw text that must not be parsed".into(),
                    retry_after_ms: 0,
                    protocol_min: 6,
                    protocol_max: 7,
                })),
            },
        )
        .await
        .unwrap();
    });
    let error = handshake::run_with_proof(
        &mut client,
        &identity,
        &mut 0,
        &[1; 32],
        "h:7600",
        None,
        proof_for(&identity),
    )
    .await
    .unwrap_err();
    let text = error.to_string();
    assert!(text.contains("6..=7"), "{text}");
    assert!(text.contains("update the client or the server"), "{text}");
    assert!(
        !text.contains("raw text"),
        "message is not used for branching"
    );
    sender.await.unwrap();
}

#[test]
fn unknown_error_code_is_internal_and_message_is_not_parsed() {
    let unknown = Error {
        code: 9999,
        message: "UNSUPPORTED_VERSION update the client or the server".into(),
        ..Default::default()
    };
    assert_eq!(v5_error::code(&unknown), ErrorCode::Internal);
    let normalized = v5_error::normalize(&unknown);
    assert_eq!(normalized.code, ErrorCode::Internal as i32);
    assert_eq!(
        v5::codes::error_code_or_internal(unknown.code),
        ErrorCode::Internal
    );
    let unsupported = Error {
        code: ErrorCode::UnsupportedVersion as i32,
        message: "ignore me".into(),
        protocol_min: 5,
        protocol_max: 6,
        ..Default::default()
    };
    assert_eq!(v5_error::code(&unsupported), ErrorCode::UnsupportedVersion);
    assert!(v5_error::display_message(&unsupported).contains("5..=6"));
}

#[tokio::test]
async fn framing_maps_unknown_error_frame_to_internal_payload() {
    let (mut server, mut client) = tokio::io::duplex(4096);
    let sender = tokio::spawn(async move {
        framing::send_server_frame(
            &mut server,
            &ServerFrame {
                request_id: 7,
                body: Some(server_frame::Body::Error(Error {
                    code: 4242,
                    message: "mystery".into(),
                    ..Default::default()
                })),
            },
        )
        .await
        .unwrap();
    });
    let packet = framing::read(&mut client).await.unwrap();
    assert_eq!(packet.packet_id, vnox_client::proto::payloads::PID_ERROR);
    assert_eq!(packet.request_id, 7);
    assert_eq!(packet.error.unwrap().code, ErrorCode::Internal as i32);
    let payload: wire::Error = wire::decode(&packet.payload).unwrap();
    assert_eq!(payload.code, ErrorCode::Internal as u32);
    sender.await.unwrap();
}

#[test]
fn every_error_code_roundtrips_and_legacy_mappings_stay_complete() {
    for code in [
        ErrorCode::Unspecified,
        ErrorCode::InvalidRequest,
        ErrorCode::UnsupportedVersion,
        ErrorCode::AuthFailed,
        ErrorCode::SessionExpired,
        ErrorCode::Forbidden,
        ErrorCode::NotFound,
        ErrorCode::Conflict,
        ErrorCode::RateLimited,
        ErrorCode::QuotaExceeded,
        ErrorCode::PayloadTooLarge,
        ErrorCode::NotSupported,
        ErrorCode::CapabilityRequired,
        ErrorCode::Unavailable,
        ErrorCode::Internal,
    ] {
        assert_eq!(v5::codes::error_code_or_internal(code as i32), code);
    }
    assert_eq!(v5::codes::from_storage_error(11), ErrorCode::Internal);
    assert_eq!(v5::codes::from_v4_u32(0x01), ErrorCode::UnsupportedVersion);
    assert_eq!(v5::codes::from_v4_u32(0x04), ErrorCode::Forbidden);
    assert_eq!(v5::codes::from_v4_u32(0x05), ErrorCode::NotFound);
    assert_eq!(v5::codes::from_v4_u32(0x08), ErrorCode::Unavailable);
    assert_eq!(v5::codes::from_v4_u32(0x33), ErrorCode::Internal);
}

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
