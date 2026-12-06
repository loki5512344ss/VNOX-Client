use super::{
    NetCommand, NetEvent, framing, incoming, mpsc, valid_blob, valid_device, valid_to_device, wire,
    write_command,
};
use prost::Message;
use tokio::io::AsyncReadExt;

const REQUEST_ID: &str = "12345678-1234-4234-8234-123456789abc";
const ACCOUNT_ID: &str = "87654321-4321-4321-8321-cba987654321";

#[tokio::test]
async fn dm_start_preserves_additive_peer_account_without_inventing_legacy_identity() {
    for account in ["", ACCOUNT_ID] {
        let mut bytes = vec![0x0a, 2, b'd', b'm'];
        if !account.is_empty() {
            bytes.extend_from_slice(&[0x32, 36]);
            bytes.extend_from_slice(account.as_bytes());
        }
        let decoded: wire::DmStartResponse = wire::decode(&bytes).unwrap();
        assert_eq!(decoded.other_account_id, account);
        let (tx, mut rx) = mpsc::channel(1);
        crate::net::features::internal::dispatch::incoming(0x0060, &bytes, &tx)
            .await
            .unwrap();
        let NetEvent::DmStart {
            dm_id,
            other_account_id,
            ..
        } = rx.try_recv().unwrap()
        else {
            panic!("expected DM start event");
        };
        assert_eq!(dm_id, "dm");
        assert_eq!(other_account_id, account);
    }
}

fn requests() -> Vec<NetCommand> {
    vec![
        NetCommand::DeviceRequest(wire::DeviceRequest {
            request_id: REQUEST_ID.into(),
            body: Some(wire::device_request::Body::PrekeyCount(
                wire::DevicePrekeyCount {},
            )),
        }),
        NetCommand::ToDeviceRequest(wire::ToDeviceRequest {
            request_id: REQUEST_ID.into(),
            body: Some(wire::to_device_request::Body::Pull(wire::ToDevicePull {
                limit: 16,
            })),
        }),
        NetCommand::OpaqueBlobRequest(wire::OpaqueBlobRequest {
            request_id: REQUEST_ID.into(),
            body: Some(wire::opaque_blob_request::Body::Get(wire::OpaqueBlobGet {
                key: "olm.account".into(),
            })),
        }),
    ]
}

fn event_error(event: NetEvent) -> (String, wire::Phase1Error) {
    match event {
        NetEvent::DeviceResult(wire::DeviceResult {
            request_id,
            outcome: Some(wire::device_result::Outcome::Error(error)),
        })
        | NetEvent::ToDeviceResult(wire::ToDeviceResult {
            request_id,
            outcome: Some(wire::to_device_result::Outcome::Error(error)),
        })
        | NetEvent::OpaqueBlobResult(wire::OpaqueBlobResult {
            request_id,
            outcome: Some(wire::opaque_blob_result::Outcome::Error(error)),
        }) => (request_id, error),
        other => panic!("expected typed error, got {other:?}"),
    }
}

#[tokio::test]
async fn unsupported_commands_emit_correlated_capability_errors_without_writing() {
    for command in requests() {
        let (mut stream, mut peer) = tokio::io::duplex(4096);
        let (tx, mut rx) = mpsc::channel(1);
        let mut seq = 7;
        write_command(false, &mut stream, &mut seq, &command, &tx)
            .await
            .unwrap();
        let (request_id, error) = event_error(rx.try_recv().unwrap());
        assert_eq!(request_id, REQUEST_ID);
        assert_eq!(error.code, wire::Phase1ErrorCode::CapabilityRequired as i32);
        assert_eq!(seq, 7);
        drop(stream);
        let mut bytes = Vec::new();
        peer.read_to_end(&mut bytes).await.unwrap();
        assert!(bytes.is_empty());
    }
}

#[tokio::test]
async fn command_packets_use_allocated_ids_and_preserve_request_ids() {
    for (command, expected_pid, expected_tail) in requests()
        .into_iter()
        .zip([0x0250, 0x0252, 0x0254])
        .zip([
            vec![0x32, 0],
            vec![0x1a, 2, 8, 16],
            vec![
                0x1a, 13, 0x0a, 11, b'o', b'l', b'm', b'.', b'a', b'c', b'c', b'o', b'u', b'n',
                b't',
            ],
        ])
        .map(|((cmd, pid), tail)| (cmd, pid, tail))
    {
        let (mut stream, mut peer) = tokio::io::duplex(4096);
        let (tx, mut rx) = mpsc::channel(1);
        let mut seq = 3;
        write_command(true, &mut stream, &mut seq, &command, &tx)
            .await
            .unwrap();
        let packet = framing::read(&mut peer).await.unwrap();
        assert_eq!(packet.packet_id, expected_pid);
        assert_eq!(packet.sequence, 3);
        let mut expected = vec![0x0a, 36];
        expected.extend_from_slice(REQUEST_ID.as_bytes());
        expected.extend_from_slice(&expected_tail);
        assert_eq!(packet.payload, expected);
        assert_eq!(seq, 4);
        assert!(rx.try_recv().is_err());
    }
}

#[tokio::test]
async fn incoming_results_are_negotiated_and_keep_server_correlation() {
    let error = wire::Phase1Error {
        code: wire::Phase1ErrorCode::NotFound as i32,
        message: "not found".into(),
    };
    let cases = [
        (
            0x0251,
            wire::DeviceResult {
                request_id: REQUEST_ID.into(),
                outcome: Some(wire::device_result::Outcome::Error(error.clone())),
            }
            .encode_to_vec(),
        ),
        (
            0x0253,
            wire::ToDeviceResult {
                request_id: REQUEST_ID.into(),
                outcome: Some(wire::to_device_result::Outcome::Error(error.clone())),
            }
            .encode_to_vec(),
        ),
        (
            0x0255,
            wire::OpaqueBlobResult {
                request_id: REQUEST_ID.into(),
                outcome: Some(wire::opaque_blob_result::Outcome::Error(error)),
            }
            .encode_to_vec(),
        ),
    ];
    for (pid, payload) in cases {
        let (tx, mut rx) = mpsc::channel(1);
        crate::net::features::internal::dispatch::incoming_negotiated(pid, &payload, &tx, false)
            .await
            .unwrap();
        assert!(rx.try_recv().is_err());
        crate::net::features::internal::dispatch::incoming_negotiated(pid, &payload, &tx, true)
            .await
            .unwrap();
        let (request_id, error) = event_error(rx.try_recv().unwrap());
        assert_eq!(request_id, REQUEST_ID);
        assert_eq!(error.code, wire::Phase1ErrorCode::NotFound as i32);
    }
}

#[test]
fn phase1_capability_tags_are_additive_and_default_false() {
    assert!(!wire::Session::decode(&[][..]).unwrap().lnex_phase1);
    assert!(!wire::ClientFeatures::decode(&[][..]).unwrap().lnex_phase1);
    assert!(wire::Session::decode(&[0x48, 1][..]).unwrap().lnex_phase1);
    assert!(
        wire::ClientFeatures::decode(&[0x20, 1][..])
            .unwrap()
            .lnex_phase1
    );
    assert_eq!(
        wire::Session {
            lnex_phase1: true,
            ..Default::default()
        }
        .encode_to_vec(),
        [0x48, 1]
    );
    assert_eq!(
        wire::ClientFeatures {
            lnex_phase1: true,
            ..Default::default()
        }
        .encode_to_vec(),
        [0x20, 1]
    );
}

#[tokio::test]
async fn bounded_validation_rejects_bad_values_before_writing() {
    let mut commands = vec![
        NetCommand::DeviceRequest(wire::DeviceRequest {
            request_id: REQUEST_ID.into(),
            body: None,
        }),
        NetCommand::DeviceRequest(wire::DeviceRequest {
            request_id: REQUEST_ID.into(),
            body: Some(wire::device_request::Body::Register(wire::DeviceRegister {
                bundle: Some(wire::DeviceBundle {
                    identity_ed25519: vec![0; 31],
                    identity_curve25519: vec![0; 32],
                }),
            })),
        }),
        NetCommand::DeviceRequest(wire::DeviceRequest {
            request_id: REQUEST_ID.into(),
            body: Some(wire::device_request::Body::PublishPrekeys(
                wire::DevicePublishPrekeys { prekeys: vec![] },
            )),
        }),
        NetCommand::DeviceRequest(wire::DeviceRequest {
            request_id: REQUEST_ID.into(),
            body: Some(wire::device_request::Body::List(wire::DeviceList {
                account_id: "not-a-uuid".into(),
            })),
        }),
    ];
    for limit in [0, 17] {
        commands.push(NetCommand::ToDeviceRequest(wire::ToDeviceRequest {
            request_id: REQUEST_ID.into(),
            body: Some(wire::to_device_request::Body::Pull(wire::ToDevicePull {
                limit,
            })),
        }));
    }
    for ciphertext in [vec![], vec![0; 16_385]] {
        commands.push(NetCommand::ToDeviceRequest(wire::ToDeviceRequest {
            request_id: REQUEST_ID.into(),
            body: Some(wire::to_device_request::Body::Send(wire::ToDeviceSend {
                recipient_account_id: ACCOUNT_ID.into(),
                recipient_device_id: "ab".repeat(32),
                algorithm: "ln.encryption.olm.v1".into(),
                message_type: 0,
                ciphertext,
            })),
        }));
    }
    for key in ["../secret".to_string(), "A".into(), "a".repeat(65)] {
        commands.push(NetCommand::OpaqueBlobRequest(wire::OpaqueBlobRequest {
            request_id: REQUEST_ID.into(),
            body: Some(wire::opaque_blob_request::Body::Get(wire::OpaqueBlobGet {
                key,
            })),
        }));
    }
    commands.push(NetCommand::OpaqueBlobRequest(wire::OpaqueBlobRequest {
        request_id: REQUEST_ID.into(),
        body: Some(wire::opaque_blob_request::Body::Put(wire::OpaqueBlobPut {
            key: "olm".into(),
            ciphertext: vec![0; 65_537],
        })),
    }));
    for command in commands {
        let (mut stream, mut peer) = tokio::io::duplex(1024);
        let (tx, mut rx) = mpsc::channel(1);
        let mut seq = 9;
        write_command(true, &mut stream, &mut seq, &command, &tx)
            .await
            .unwrap();
        let (request_id, error) = event_error(rx.try_recv().unwrap());
        assert_eq!(request_id, REQUEST_ID);
        assert_eq!(error.code, wire::Phase1ErrorCode::InvalidRequest as i32);
        assert_eq!(seq, 9);
        drop(stream);
        let mut bytes = Vec::new();
        peer.read_to_end(&mut bytes).await.unwrap();
        assert!(bytes.is_empty());
    }
}

#[test]
fn prekey_publication_rejects_reused_ids_and_duplicate_material() {
    let prekey = |id: &str, byte| wire::PublicPrekey {
        key_id: id.into(),
        key: vec![byte; 32],
    };
    let request = |prekeys| wire::DeviceRequest {
        request_id: REQUEST_ID.into(),
        body: Some(wire::device_request::Body::PublishPrekeys(
            wire::DevicePublishPrekeys { prekeys },
        )),
    };
    assert!(valid_device(&request(vec![
        prekey("1", 1),
        prekey("9223372036854775807", 2)
    ])));
    for prekeys in [
        vec![],
        vec![prekey("01", 1)],
        vec![prekey("0", 1)],
        vec![prekey("-1", 1)],
        vec![prekey("9223372036854775808", 1)],
        vec![prekey("1", 1), prekey("1", 2)],
        vec![prekey("2", 1), prekey("1", 2)],
        vec![prekey("1", 1), prekey("2", 1)],
        (1..=101).map(|id| prekey(&id.to_string(), id)).collect(),
        vec![wire::PublicPrekey {
            key_id: "1".into(),
            key: vec![0; 33],
        }],
    ] {
        assert!(!valid_device(&request(prekeys)));
    }
    assert!(valid_device(&request(
        (1..=100).map(|id| prekey(&id.to_string(), id)).collect()
    )));
}

#[test]
fn send_ack_and_blob_limits_accept_exact_boundaries_and_reject_invalid_metadata() {
    let send = wire::ToDeviceSend {
        recipient_account_id: ACCOUNT_ID.into(),
        recipient_device_id: "ab".repeat(32),
        algorithm: "ln.encryption.olm.v1".into(),
        message_type: 1,
        ciphertext: vec![0; 16_384],
    };
    let request = |send| wire::ToDeviceRequest {
        request_id: REQUEST_ID.into(),
        body: Some(wire::to_device_request::Body::Send(send)),
    };
    assert!(valid_to_device(&request(send.clone())));
    let mut wrong = send.clone();
    wrong.message_type = 2;
    assert!(!valid_to_device(&request(wrong)));
    let mut wrong = send.clone();
    wrong.algorithm = "plaintext".into();
    assert!(!valid_to_device(&request(wrong)));
    let mut wrong = send.clone();
    wrong.recipient_device_id = "AB".repeat(32);
    assert!(!valid_to_device(&request(wrong)));
    let mut wrong = send;
    wrong.recipient_account_id = ACCOUNT_ID.to_uppercase();
    assert!(!valid_to_device(&request(wrong)));
    let ack = |delivery_ids| wire::ToDeviceRequest {
        request_id: REQUEST_ID.into(),
        body: Some(wire::to_device_request::Body::Ack(wire::ToDeviceAck {
            delivery_ids,
        })),
    };
    let ids: Vec<String> = (1..=64)
        .map(|id| uuid::Uuid::from_u128(id).to_string())
        .collect();
    assert!(valid_to_device(&ack(ids.clone())));
    for ids in [
        vec![],
        vec![REQUEST_ID.into(), REQUEST_ID.into()],
        vec!["invalid".into()],
        {
            let mut too_many = ids;
            too_many.push(REQUEST_ID.into());
            too_many
        },
    ] {
        assert!(!valid_to_device(&ack(ids)));
    }
    let blob = |key, ciphertext| wire::OpaqueBlobRequest {
        request_id: REQUEST_ID.into(),
        body: Some(wire::opaque_blob_request::Body::Put(wire::OpaqueBlobPut {
            key,
            ciphertext,
        })),
    };
    assert!(valid_blob(&blob("0".repeat(64), vec![0; 65_536])));
    assert!(!valid_blob(&blob("key".into(), vec![])));
    assert!(!valid_blob(&blob("key".into(), vec![0; 65_537])));
    for key in ["", ".key", "Key", "key/part", "key key", "é"] {
        assert!(!valid_blob(&blob(key.into(), vec![1])));
    }
}

#[tokio::test]
async fn result_gate_precedes_decode_and_enforces_response_byte_budget() {
    let (tx, mut rx) = mpsc::channel(1);
    assert!(incoming(false, 0x0251, &[0xff], &tx).await.unwrap());
    assert!(incoming(true, 0x0251, &[0xff], &tx).await.is_err());
    assert!(
        incoming(true, 0x0253, &vec![0; 1_048_577], &tx)
            .await
            .is_err()
    );
    assert!(rx.try_recv().is_err());
}
