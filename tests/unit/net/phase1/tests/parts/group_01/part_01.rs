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
        assert_eq!(packet.request_id, 4);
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
