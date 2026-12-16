use super::support::{ACCOUNT_ID, Harness, device_id};
use vnox_client::proto::devices::{
    self, DeviceBundle, DeviceClaimPrekey, DeviceClaimPrekeyReply, DeviceList, DeviceListReply,
    DevicePrekeyCount, DevicePrekeyCountReply, DevicePublishPrekeys, DevicePublishPrekeysReply,
    DeviceRegister, DeviceRegisterReply, DeviceReply, DeviceRequest, DeviceResult, PublicDevice,
    PublicPrekey, device_reply, device_request, device_result,
};
use vnox_client::proto::types::{NetCommand, NetEvent};
use vnox_client::proto::v5::{self, client_frame, server_frame};

fn device_command(request_id: String, body: device_request::Body) -> NetCommand {
    NetCommand::DeviceRequest(DeviceRequest {
        request_id,
        body: Some(body),
    })
}

fn expect_device_result(event: NetEvent) -> (String, device_reply::Body) {
    let NetEvent::DeviceResult(DeviceResult {
        request_id,
        outcome: Some(device_result::Outcome::Result(DeviceReply { body: Some(body) })),
    }) = event
    else {
        panic!("expected parsed device result, got {event:?}");
    };
    (request_id, body)
}

#[tokio::test]
async fn register_device_pair_roundtrips_typed_body_and_request_id() {
    let mut h = Harness::new();
    let request_id = devices::new_request_id();
    let bundle = DeviceBundle {
        identity_ed25519: vec![1; 32],
        identity_curve25519: vec![2; 32],
    };
    let command = device_command(
        request_id.clone(),
        device_request::Body::Register(DeviceRegister {
            bundle: Some(bundle.clone()),
        }),
    );
    let frame = h.send(&command).await;
    assert_ne!(frame.request_id, 0);
    assert_eq!(
        frame.body,
        Some(client_frame::Body::RegisterDevice(v5::RegisterDevice {
            bundle: Some(v5::DeviceBundle {
                identity_ed25519: vec![1; 32],
                identity_curve25519: vec![2; 32],
            }),
        }))
    );
    let device = PublicDevice {
        account_id: ACCOUNT_ID.into(),
        device_id: device_id(),
        bundle: Some(bundle),
    };
    let event = h
        .respond(
            frame.request_id,
            server_frame::Body::RegisterDeviceResult(v5::RegisterDeviceResult {
                device: Some(devices::public_device_to_v5(device.clone())),
            }),
        )
        .await;
    let (id, body) = expect_device_result(event);
    assert_eq!(id, request_id);
    assert_eq!(
        body,
        device_reply::Body::Register(DeviceRegisterReply {
            device: Some(device),
        })
    );
}

#[tokio::test]
async fn list_devices_pair_roundtrips_typed_body_and_request_id() {
    let mut h = Harness::new();
    let request_id = devices::new_request_id();
    let frame = h
        .send(&device_command(
            request_id.clone(),
            device_request::Body::List(DeviceList {
                account_id: ACCOUNT_ID.into(),
            }),
        ))
        .await;
    assert_ne!(frame.request_id, 0);
    assert_eq!(
        frame.body,
        Some(client_frame::Body::ListDevices(v5::ListDevices {
            account_id: ACCOUNT_ID.into(),
        }))
    );
    let device = PublicDevice {
        account_id: ACCOUNT_ID.into(),
        device_id: device_id(),
        bundle: Some(DeviceBundle {
            identity_ed25519: vec![1; 32],
            identity_curve25519: vec![2; 32],
        }),
    };
    let event = h
        .respond(
            frame.request_id,
            server_frame::Body::ListDevicesResult(v5::ListDevicesResult {
                devices: vec![devices::public_device_to_v5(device.clone())],
            }),
        )
        .await;
    let (id, body) = expect_device_result(event);
    assert_eq!(id, request_id);
    assert_eq!(
        body,
        device_reply::Body::List(DeviceListReply {
            devices: vec![device],
        })
    );
}

#[tokio::test]
async fn publish_prekeys_pair_roundtrips_typed_body_and_request_id() {
    let mut h = Harness::new();
    let request_id = devices::new_request_id();
    let prekey = PublicPrekey {
        key_id: "1".into(),
        key: vec![3; 32],
    };
    let frame = h
        .send(&device_command(
            request_id.clone(),
            device_request::Body::PublishPrekeys(DevicePublishPrekeys {
                prekeys: vec![prekey.clone()],
            }),
        ))
        .await;
    assert_ne!(frame.request_id, 0);
    assert_eq!(
        frame.body,
        Some(client_frame::Body::PublishPrekeys(v5::PublishPrekeys {
            prekeys: vec![v5::PublicPrekey {
                key_id: "1".into(),
                key: vec![3; 32],
            }],
        }))
    );
    let event = h
        .respond(
            frame.request_id,
            server_frame::Body::PublishPrekeysResult(v5::PublishPrekeysResult { available: 12 }),
        )
        .await;
    let (id, body) = expect_device_result(event);
    assert_eq!(id, request_id);
    assert_eq!(
        body,
        device_reply::Body::PublishPrekeys(DevicePublishPrekeysReply { available: 12 })
    );
}

#[tokio::test]
async fn claim_prekey_pair_roundtrips_typed_body_and_request_id() {
    let mut h = Harness::new();
    let request_id = devices::new_request_id();
    let mut device = PublicDevice {
        account_id: ACCOUNT_ID.into(),
        device_id: device_id(),
        bundle: Some(DeviceBundle {
            identity_ed25519: vec![1; 32],
            identity_curve25519: vec![2; 32],
        }),
    };
    let mut prekey = PublicPrekey {
        key_id: "5".into(),
        key: vec![5; 32],
    };
    device.bundle.as_mut().unwrap().identity_curve25519[0] ^= 1;
    prekey.key[0] ^= 1;
    let frame = h
        .send(&device_command(
            request_id.clone(),
            device_request::Body::ClaimPrekey(DeviceClaimPrekey {
                account_id: ACCOUNT_ID.into(),
                device_id: device_id(),
            }),
        ))
        .await;
    assert_ne!(frame.request_id, 0);
    assert_eq!(
        frame.body,
        Some(client_frame::Body::ClaimPrekey(v5::ClaimPrekey {
            account_id: ACCOUNT_ID.into(),
            device_id: device_id(),
        }))
    );
    let event = h
        .respond(
            frame.request_id,
            server_frame::Body::ClaimPrekeyResult(v5::ClaimPrekeyResult {
                device: Some(devices::public_device_to_v5(device.clone())),
                prekey: Some(v5::PublicPrekey {
                    key_id: prekey.key_id.clone(),
                    key: prekey.key.clone(),
                }),
            }),
        )
        .await;
    let (id, body) = expect_device_result(event);
    assert_eq!(id, request_id);
    assert_eq!(
        body,
        device_reply::Body::ClaimPrekey(DeviceClaimPrekeyReply {
            device: Some(device),
            prekey: Some(prekey),
        })
    );
}

#[tokio::test]
async fn count_prekeys_pair_roundtrips_typed_body_and_request_id() {
    let mut h = Harness::new();
    let request_id = devices::new_request_id();
    let frame = h
        .send(&device_command(
            request_id.clone(),
            device_request::Body::PrekeyCount(DevicePrekeyCount {}),
        ))
        .await;
    assert_ne!(frame.request_id, 0);
    assert_eq!(
        frame.body,
        Some(client_frame::Body::CountPrekeys(v5::CountPrekeys {}))
    );
    let event = h
        .respond(
            frame.request_id,
            server_frame::Body::CountPrekeysResult(v5::CountPrekeysResult { available: 8 }),
        )
        .await;
    let (id, body) = expect_device_result(event);
    assert_eq!(id, request_id);
    assert_eq!(
        body,
        device_reply::Body::PrekeyCount(DevicePrekeyCountReply { available: 8 })
    );
}
