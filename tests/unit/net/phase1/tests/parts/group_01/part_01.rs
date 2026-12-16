use super::{Negotiated, State};
use crate::proto::{
    devices::{self, DevicePrekeyCount, DeviceRequest, OpaqueBlobGet, OpaqueBlobRequest,
        ToDevicePull, ToDeviceRequest, device_request, opaque_blob_request, to_device_request},
    framing,
    types::{NetCommand, NetEvent},
    v5::{self, Error, ErrorCode, ServerFrame, client_frame, server_frame},
    wire,
};
use prost::Message;
use tokio::io::AsyncReadExt;
use tokio::sync::mpsc;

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
        NetCommand::DeviceRequest(DeviceRequest {
            request_id: REQUEST_ID.into(),
            body: Some(device_request::Body::PrekeyCount(DevicePrekeyCount {})),
        }),
        NetCommand::ToDeviceRequest(ToDeviceRequest {
            request_id: REQUEST_ID.into(),
            body: Some(to_device_request::Body::Pull(ToDevicePull { limit: 16 })),
        }),
        NetCommand::OpaqueBlobRequest(OpaqueBlobRequest {
            request_id: REQUEST_ID.into(),
            body: Some(opaque_blob_request::Body::Get(OpaqueBlobGet {
                key: "olm.account".into(),
            })),
        }),
    ]
}

fn event_error(event: NetEvent) -> (String, v5::Error) {
    match event {
        NetEvent::DeviceResult(devices::DeviceResult {
            request_id,
            outcome: Some(devices::device_result::Outcome::Error(error)),
        })
        | NetEvent::ToDeviceResult(devices::ToDeviceResult {
            request_id,
            outcome: Some(devices::to_device_result::Outcome::Error(error)),
        })
        | NetEvent::OpaqueBlobResult(devices::OpaqueBlobResult {
            request_id,
            outcome: Some(devices::opaque_blob_result::Outcome::Error(error)),
        }) => (request_id, error),
        NetEvent::MediaSessionResult(Err(error)) => (String::new(), error),
        other => panic!("expected typed error, got {other:?}"),
    }
}

#[tokio::test]
async fn unsupported_commands_emit_correlated_capability_errors_without_writing() {
    let mut commands = requests();
    commands.push(NetCommand::GetMediaSession {
        channel_id: "voice".into(),
    });
    for command in commands {
        let is_media = matches!(command, NetCommand::GetMediaSession { .. });
        let mut state = State::new();
        let (mut stream, mut peer) = tokio::io::duplex(4096);
        let (tx, mut rx) = mpsc::channel(1);
        let mut seq = 7;
        state
            .write_command(Negotiated::default(), &mut stream, &mut seq, &command, &tx)
            .await
            .unwrap();
        let (request_id, error) = event_error(rx.try_recv().unwrap());
        assert_eq!(request_id, if is_media { "" } else { REQUEST_ID });
        assert_eq!(error.code, ErrorCode::CapabilityRequired as i32);
        assert_eq!(seq, 7);
        drop(stream);
        let mut bytes = Vec::new();
        peer.read_to_end(&mut bytes).await.unwrap();
        assert!(bytes.is_empty());
    }
}

#[tokio::test]
async fn command_frames_use_nonzero_request_ids_and_typed_bodies() {
    let cases = [
        (
            requests().remove(0),
            client_frame::Body::CountPrekeys(v5::CountPrekeys {}),
        ),
        (
            requests().remove(1),
            client_frame::Body::PullToDevice(v5::PullToDevice { limit: 16 }),
        ),
        (
            requests().remove(2),
            client_frame::Body::GetBlob(v5::GetBlob {
                key: "olm.account".into(),
            }),
        ),
    ];
    for (command, expected) in cases {
        let mut state = State::new();
        let (mut stream, mut peer) = tokio::io::duplex(4096);
        let (tx, mut rx) = mpsc::channel(1);
        let mut seq = 3;
        state
            .write_command(Negotiated::all(), &mut stream, &mut seq, &command, &tx)
            .await
            .unwrap();
        let frame = framing::read_client_frame(&mut peer).await.unwrap();
        assert_ne!(frame.request_id, 0);
        assert_eq!(
            frame.request_id,
            devices::frame_request_id(REQUEST_ID).expect("frame id")
        );
        assert_eq!(frame.body, Some(expected));
        assert_eq!(seq, 4);
        assert!(rx.try_recv().is_err());
    }
}

#[tokio::test]
async fn incoming_results_are_correlated_by_echoed_frame_request_id() {
    for command in requests() {
        let mut state = State::new();
        let (mut stream, mut peer) = tokio::io::duplex(4096);
        let (tx, mut rx) = mpsc::channel(1);
        let mut seq = 0;
        state
            .write_command(Negotiated::all(), &mut stream, &mut seq, &command, &tx)
            .await
            .unwrap();
        let request = framing::read_client_frame(&mut peer).await.unwrap();
        let error = Error {
            code: ErrorCode::NotFound as i32,
            message: "not found".into(),
            ..Default::default()
        };
        for request_id in [request.request_id.wrapping_add(1), request.request_id] {
            framing::send_server_frame(
                &mut peer,
                &ServerFrame {
                    request_id,
                    body: Some(server_frame::Body::Error(error.clone())),
                },
            )
            .await
            .unwrap();
            let packet = framing::read(&mut stream).await.unwrap();
            if request_id != request.request_id {
                assert!(state.incoming(&packet).is_none());
                continue;
            }
            let (request_id, error) = event_error(state.incoming(&packet).expect("correlated"));
            assert_eq!(request_id, REQUEST_ID);
            assert_eq!(error.code, ErrorCode::NotFound as i32);
        }
        assert!(rx.try_recv().is_err());
    }
}

#[test]
fn lnex_phase1_capability_tags_are_additive_and_default_false() {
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
