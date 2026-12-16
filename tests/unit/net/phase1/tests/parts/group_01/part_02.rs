use crate::net::dm::device_validate::{command_body, valid_body};

fn valid_device(request: &crate::proto::devices::DeviceRequest) -> bool {
    let command = NetCommand::DeviceRequest(request.clone());
    command_body(&command)
        .is_some_and(|(body, _)| body.is_some_and(|body| valid_body(&body)))
}

fn valid_to_device(request: &crate::proto::devices::ToDeviceRequest) -> bool {
    let command = NetCommand::ToDeviceRequest(request.clone());
    command_body(&command)
        .is_some_and(|(body, _)| body.is_some_and(|body| valid_body(&body)))
}

fn valid_blob(request: &crate::proto::devices::OpaqueBlobRequest) -> bool {
    let command = NetCommand::OpaqueBlobRequest(request.clone());
    command_body(&command)
        .is_some_and(|(body, _)| body.is_some_and(|body| valid_body(&body)))
}

#[test]
fn prekey_publication_rejects_reused_ids_and_duplicate_material() {
    let prekey = |id: &str, byte| crate::proto::devices::PublicPrekey {
        key_id: id.into(),
        key: vec![byte; 32],
    };
    let request = |prekeys| crate::proto::devices::DeviceRequest {
        request_id: REQUEST_ID.into(),
        body: Some(crate::proto::devices::device_request::Body::PublishPrekeys(
            crate::proto::devices::DevicePublishPrekeys { prekeys },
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
        vec![crate::proto::devices::PublicPrekey {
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
    let send = crate::proto::devices::ToDeviceSend {
        recipient_account_id: ACCOUNT_ID.into(),
        recipient_device_id: "ab".repeat(32),
        algorithm: "ln.encryption.olm.v1".into(),
        message_type: 1,
        ciphertext: vec![0; 16_384],
    };
    let request = |send| crate::proto::devices::ToDeviceRequest {
        request_id: REQUEST_ID.into(),
        body: Some(crate::proto::devices::to_device_request::Body::Send(send)),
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
    let ack = |delivery_ids| crate::proto::devices::ToDeviceRequest {
        request_id: REQUEST_ID.into(),
        body: Some(crate::proto::devices::to_device_request::Body::Ack(
            crate::proto::devices::ToDeviceAck { delivery_ids },
        )),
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
    let blob = |key, ciphertext| crate::proto::devices::OpaqueBlobRequest {
        request_id: REQUEST_ID.into(),
        body: Some(crate::proto::devices::opaque_blob_request::Body::Put(
            crate::proto::devices::OpaqueBlobPut { key, ciphertext },
        )),
    };
    assert!(valid_blob(&blob("0".repeat(64), vec![0; 65_536])));
    assert!(!valid_blob(&blob("key".into(), vec![])));
    assert!(!valid_blob(&blob("key".into(), vec![0; 65_537])));
    for key in ["", ".key", "Key", "key/part", "key key", "é"] {
        assert!(!valid_blob(&blob(key.into(), vec![1])));
    }
}

#[tokio::test]
async fn bounded_validation_rejects_bad_values_before_writing() {
    let mut commands = vec![
        NetCommand::DeviceRequest(crate::proto::devices::DeviceRequest {
            request_id: REQUEST_ID.into(),
            body: None,
        }),
        NetCommand::DeviceRequest(crate::proto::devices::DeviceRequest {
            request_id: REQUEST_ID.into(),
            body: Some(crate::proto::devices::device_request::Body::Register(
                crate::proto::devices::DeviceRegister {
                    bundle: Some(crate::proto::devices::DeviceBundle {
                        identity_ed25519: vec![0; 31],
                        identity_curve25519: vec![0; 32],
                    }),
                },
            )),
        }),
        NetCommand::DeviceRequest(crate::proto::devices::DeviceRequest {
            request_id: REQUEST_ID.into(),
            body: Some(crate::proto::devices::device_request::Body::PublishPrekeys(
                crate::proto::devices::DevicePublishPrekeys { prekeys: vec![] },
            )),
        }),
        NetCommand::DeviceRequest(crate::proto::devices::DeviceRequest {
            request_id: REQUEST_ID.into(),
            body: Some(crate::proto::devices::device_request::Body::List(
                crate::proto::devices::DeviceList {
                    account_id: "not-a-uuid".into(),
                },
            )),
        }),
        NetCommand::GetMediaSession {
            channel_id: String::new(),
        },
        NetCommand::GetMediaSession {
            channel_id: "x".repeat(129),
        },
    ];
    for limit in [0, 17] {
        commands.push(NetCommand::ToDeviceRequest(
            crate::proto::devices::ToDeviceRequest {
                request_id: REQUEST_ID.into(),
                body: Some(crate::proto::devices::to_device_request::Body::Pull(
                    crate::proto::devices::ToDevicePull { limit },
                )),
            },
        ));
    }
    for ciphertext in [vec![], vec![0; 16_385]] {
        commands.push(NetCommand::ToDeviceRequest(
            crate::proto::devices::ToDeviceRequest {
                request_id: REQUEST_ID.into(),
                body: Some(crate::proto::devices::to_device_request::Body::Send(
                    crate::proto::devices::ToDeviceSend {
                        recipient_account_id: ACCOUNT_ID.into(),
                        recipient_device_id: "ab".repeat(32),
                        algorithm: "ln.encryption.olm.v1".into(),
                        message_type: 0,
                        ciphertext,
                    },
                )),
            },
        ));
    }
    for key in ["../secret".to_string(), "A".into(), "a".repeat(65)] {
        commands.push(NetCommand::OpaqueBlobRequest(
            crate::proto::devices::OpaqueBlobRequest {
                request_id: REQUEST_ID.into(),
                body: Some(crate::proto::devices::opaque_blob_request::Body::Get(
                    crate::proto::devices::OpaqueBlobGet { key },
                )),
            },
        ));
    }
    commands.push(NetCommand::OpaqueBlobRequest(
        crate::proto::devices::OpaqueBlobRequest {
            request_id: REQUEST_ID.into(),
            body: Some(crate::proto::devices::opaque_blob_request::Body::Put(
                crate::proto::devices::OpaqueBlobPut {
                    key: "olm".into(),
                    ciphertext: vec![0; 65_537],
                },
            )),
        },
    ));
    for command in commands {
        let is_media = matches!(command, NetCommand::GetMediaSession { .. });
        let mut state = State::new();
        let (mut stream, mut peer) = tokio::io::duplex(1024);
        let (tx, mut rx) = mpsc::channel(1);
        let mut seq = 9;
        state
            .write_command(Negotiated::all(), &mut stream, &mut seq, &command, &tx)
            .await
            .unwrap();
        let (request_id, error) = event_error(rx.try_recv().unwrap());
        assert_eq!(request_id, if is_media { "" } else { REQUEST_ID });
        assert_eq!(error.code, ErrorCode::InvalidRequest as i32);
        assert_eq!(seq, 9);
        drop(stream);
        let mut bytes = Vec::new();
        peer.read_to_end(&mut bytes).await.unwrap();
        assert!(bytes.is_empty());
    }
}

#[tokio::test]
async fn unmatched_results_are_ignored_without_emitting_events() {
    let mut state = State::new();
    let (mut stream, mut peer) = tokio::io::duplex(4096);
    framing::send_server_frame(
        &mut peer,
        &ServerFrame {
            request_id: 99,
            body: Some(server_frame::Body::MediaSession(v5::MediaSession {
                channel_id: "voice".into(),
                ..Default::default()
            })),
        },
    )
    .await
    .unwrap();
    let packet = framing::read(&mut stream).await.unwrap();
    assert!(state.incoming(&packet).is_none());
}
