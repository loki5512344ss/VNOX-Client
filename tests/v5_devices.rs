#[path = "v5_devices/binding_pairs.rs"]
mod binding_pairs;
#[path = "v5_devices/delivery_pairs.rs"]
mod delivery_pairs;
#[path = "v5_devices/device_pairs.rs"]
mod device_pairs;
#[path = "v5_devices/support.rs"]
mod support;

use support::Harness;
use vnox_client::net::invite;
use vnox_client::proto::devices::{
    self, DevicePrekeyCount, DeviceRequest, OpaqueBlobGet, OpaqueBlobRequest, PublicPrekey,
    ToDevicePull, ToDeviceRequest, device_request, device_result, opaque_blob_request,
    to_device_request, to_device_result,
};
use vnox_client::proto::framing;
use vnox_client::proto::types::{NetCommand, NetEvent};
use vnox_client::proto::v5::{self, Error, ErrorCode, client_frame, server_frame};

#[tokio::test]
async fn top_level_conflict_error_reaches_device_and_delivery_callers() {
    let commands = [
        (
            NetCommand::DeviceRequest(DeviceRequest {
                request_id: devices::new_request_id(),
                body: Some(device_request::Body::PublishPrekeys(
                    devices::DevicePublishPrekeys {
                        prekeys: vec![PublicPrekey {
                            key_id: "1".into(),
                            key: vec![3; 32],
                        }],
                    },
                )),
            }),
            "device",
        ),
        (
            NetCommand::ToDeviceRequest(ToDeviceRequest {
                request_id: devices::new_request_id(),
                body: Some(to_device_request::Body::Pull(ToDevicePull { limit: 1 })),
            }),
            "delivery",
        ),
    ];
    for (index, (command, kind)) in commands.into_iter().enumerate() {
        let mut h = Harness::new();
        let frame = h.send(&command).await;
        let error = Error {
            code: ErrorCode::Conflict as i32,
            message: "one-time keys exhausted".into(),
            ..Default::default()
        };
        let event = h
            .respond(frame.request_id, server_frame::Body::Error(error.clone()))
            .await;
        match (index, event) {
            (
                0,
                NetEvent::DeviceResult(devices::DeviceResult {
                    request_id,
                    outcome: Some(device_result::Outcome::Error(received)),
                }),
            ) => {
                assert_eq!(
                    request_id,
                    match &command {
                        NetCommand::DeviceRequest(request) => request.request_id.clone(),
                        _ => unreachable!(),
                    }
                );
                assert_eq!(received.code, error.code);
            }
            (
                1,
                NetEvent::ToDeviceResult(devices::ToDeviceResult {
                    request_id,
                    outcome: Some(to_device_result::Outcome::Error(received)),
                }),
            ) => {
                assert_eq!(
                    request_id,
                    match &command {
                        NetCommand::ToDeviceRequest(request) => request.request_id.clone(),
                        _ => unreachable!(),
                    }
                );
                assert_eq!(received.code, error.code);
            }
            (_, other) => panic!("expected {kind} conflict error, got {other:?}"),
        }
    }
}

#[tokio::test]
async fn top_level_capability_required_error_reaches_callers() {
    let commands = [
        NetCommand::DeviceRequest(DeviceRequest {
            request_id: devices::new_request_id(),
            body: Some(device_request::Body::PrekeyCount(DevicePrekeyCount {})),
        }),
        NetCommand::GetMediaSession {
            channel_id: "voice-1".into(),
        },
    ];
    for (index, command) in commands.into_iter().enumerate() {
        let mut h = Harness::new();
        let frame = h.send(&command).await;
        let event = h
            .respond(
                frame.request_id,
                server_frame::Body::Error(Error {
                    code: ErrorCode::CapabilityRequired as i32,
                    message: "capability was not negotiated".into(),
                    ..Default::default()
                }),
            )
            .await;
        match (index, event) {
            (
                0,
                NetEvent::DeviceResult(devices::DeviceResult {
                    outcome: Some(device_result::Outcome::Error(error)),
                    ..
                }),
            )
            | (1, NetEvent::MediaSessionResult(Err(error))) => {
                assert_eq!(error.code, ErrorCode::CapabilityRequired as i32);
            }
            (_, other) => panic!("expected capability error, got {other:?}"),
        }
    }
}

#[tokio::test]
async fn legacy_packets_are_not_sent_for_device_group_requests() {
    let commands = [
        (
            NetCommand::DeviceRequest(DeviceRequest {
                request_id: devices::new_request_id(),
                body: Some(device_request::Body::PrekeyCount(DevicePrekeyCount {})),
            }),
            "device",
        ),
        (
            NetCommand::ToDeviceRequest(ToDeviceRequest {
                request_id: devices::new_request_id(),
                body: Some(to_device_request::Body::Pull(ToDevicePull { limit: 1 })),
            }),
            "delivery",
        ),
        (
            NetCommand::OpaqueBlobRequest(OpaqueBlobRequest {
                request_id: devices::new_request_id(),
                body: Some(opaque_blob_request::Body::Get(OpaqueBlobGet {
                    key: "olm.account".into(),
                })),
            }),
            "blob",
        ),
        (
            NetCommand::GetMediaSession {
                channel_id: "voice-1".into(),
            },
            "media",
        ),
    ];
    for (command, kind) in commands {
        let mut h = Harness::new();
        let frame = h.send(&command).await;
        assert!(
            !matches!(frame.body, Some(client_frame::Body::Legacy(_))),
            "{kind} request must not use LegacyPacket"
        );
        assert!(matches!(
            (kind, frame.body),
            ("device", Some(client_frame::Body::CountPrekeys(_)))
                | ("delivery", Some(client_frame::Body::PullToDevice(_)))
                | ("blob", Some(client_frame::Body::GetBlob(_)))
                | ("media", Some(client_frame::Body::GetMediaSession(_)))
        ));
    }
    let identity = vnox_client::crypto::identity::generate("legacy-invite");
    let (mut client, mut server) = tokio::io::duplex(4096);
    let server_task = tokio::spawn(async move {
        let frame = framing::read_client_frame(&mut server).await.unwrap();
        assert_ne!(frame.request_id, 0);
        assert!(matches!(
            frame.body,
            Some(client_frame::Body::BindInvite(_))
        ));
        framing::send_server_frame(
            &mut server,
            &v5::ServerFrame {
                request_id: frame.request_id,
                body: Some(server_frame::Body::Error(Error {
                    code: ErrorCode::InvalidRequest as i32,
                    message: "invalid invite code".into(),
                    ..Default::default()
                })),
            },
        )
        .await
        .unwrap();
    });
    let mut seq = 0;
    let error = invite::bind(
        &mut client,
        &identity,
        &"0123456789abcdef".repeat(2),
        &mut seq,
    )
    .await
    .unwrap_err();
    server_task.await.unwrap();
    assert!(error.downcast_ref::<invite::InviteRejected>().is_some());
    assert_ne!(seq, 0);
}
