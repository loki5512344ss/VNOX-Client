use super::support::{ACCOUNT_ID, DELIVERY_ID, Harness, PEER_ACCOUNT_ID, device_id};
use vnox_client::proto::devices::{
    self, OpaqueBlobDelete, OpaqueBlobDeleteReply, OpaqueBlobGet, OpaqueBlobGetReply,
    OpaqueBlobPut, OpaqueBlobPutReply, OpaqueBlobReply, OpaqueBlobRequest, ToDeviceAck,
    ToDeviceAckReply, ToDeviceEnvelope, ToDevicePull, ToDevicePullReply, ToDeviceReply,
    ToDeviceRequest, ToDeviceResult, ToDeviceSend, ToDeviceSendReply, opaque_blob_reply,
    opaque_blob_request, to_device_reply, to_device_request, to_device_result,
};
use vnox_client::proto::types::{NetCommand, NetEvent};
use vnox_client::proto::v5::{self, client_frame, server_frame};
fn delivery_command(request_id: String, body: to_device_request::Body) -> NetCommand {
    NetCommand::ToDeviceRequest(ToDeviceRequest {
        request_id,
        body: Some(body),
    })
}
fn blob_command(request_id: String, body: opaque_blob_request::Body) -> NetCommand {
    NetCommand::OpaqueBlobRequest(OpaqueBlobRequest {
        request_id,
        body: Some(body),
    })
}
fn expect_delivery_result(event: NetEvent) -> (String, to_device_reply::Body) {
    let NetEvent::ToDeviceResult(ToDeviceResult {
        request_id,
        outcome: Some(to_device_result::Outcome::Result(ToDeviceReply { body: Some(body) })),
    }) = event
    else {
        panic!("expected parsed delivery result, got {event:?}");
    };
    (request_id, body)
}
fn expect_blob_result(event: NetEvent) -> (String, opaque_blob_reply::Body) {
    let NetEvent::OpaqueBlobResult(devices::OpaqueBlobResult {
        request_id,
        outcome:
            Some(devices::opaque_blob_result::Outcome::Result(OpaqueBlobReply { body: Some(body) })),
    }) = event
    else {
        panic!("expected parsed blob result, got {event:?}");
    };
    (request_id, body)
}
#[tokio::test]
async fn send_to_device_pair_roundtrips_typed_body_and_request_id() {
    let mut h = Harness::new();
    let request_id = devices::new_request_id();
    let send = ToDeviceSend {
        recipient_account_id: PEER_ACCOUNT_ID.into(),
        recipient_device_id: device_id(),
        algorithm: "ln.encryption.olm.v1".into(),
        message_type: 1,
        ciphertext: vec![7; 8],
    };
    let frame = h
        .send(&delivery_command(
            request_id.clone(),
            to_device_request::Body::Send(send),
        ))
        .await;
    assert_ne!(frame.request_id, 0);
    assert_eq!(
        frame.body,
        Some(client_frame::Body::SendToDevice(v5::SendToDevice {
            recipient_account_id: PEER_ACCOUNT_ID.into(),
            recipient_device_id: device_id(),
            algorithm: "ln.encryption.olm.v1".into(),
            message_type: 1,
            ciphertext: vec![7; 8],
        }))
    );
    let event = h
        .respond(
            frame.request_id,
            server_frame::Body::SendToDeviceResult(v5::SendToDeviceResult {
                delivery_id: DELIVERY_ID.into(),
                ordinal: "1".into(),
            }),
        )
        .await;
    let (id, body) = expect_delivery_result(event);
    assert_eq!(id, request_id);
    assert_eq!(
        body,
        to_device_reply::Body::Send(ToDeviceSendReply {
            delivery_id: DELIVERY_ID.into(),
            ordinal: "1".into(),
        })
    );
}
#[tokio::test]
async fn pull_to_device_pair_roundtrips_typed_body_and_request_id() {
    let mut h = Harness::new();
    let request_id = devices::new_request_id();
    let frame = h
        .send(&delivery_command(
            request_id.clone(),
            to_device_request::Body::Pull(ToDevicePull { limit: 16 }),
        ))
        .await;
    assert_ne!(frame.request_id, 0);
    assert_eq!(
        frame.body,
        Some(client_frame::Body::PullToDevice(v5::PullToDevice {
            limit: 16
        }))
    );
    let envelope = ToDeviceEnvelope {
        delivery_id: DELIVERY_ID.into(),
        ordinal: "1".into(),
        sender_account_id: PEER_ACCOUNT_ID.into(),
        sender_device_id: device_id(),
        sender_key: vec![4; 32],
        algorithm: "ln.encryption.olm.v1".into(),
        message_type: 0,
        ciphertext: vec![6; 12],
    };
    let event = h
        .respond(
            frame.request_id,
            server_frame::Body::PullToDeviceResult(v5::PullToDeviceResult {
                messages: vec![v5::ToDeviceEnvelope {
                    delivery_id: envelope.delivery_id.clone(),
                    ordinal: envelope.ordinal.clone(),
                    sender_account_id: envelope.sender_account_id.clone(),
                    sender_device_id: envelope.sender_device_id.clone(),
                    sender_key: envelope.sender_key.clone(),
                    algorithm: envelope.algorithm.clone(),
                    message_type: envelope.message_type,
                    ciphertext: envelope.ciphertext.clone(),
                }],
                has_more: true,
            }),
        )
        .await;
    let (id, body) = expect_delivery_result(event);
    assert_eq!(id, request_id);
    assert_eq!(
        body,
        to_device_reply::Body::Pull(ToDevicePullReply {
            messages: vec![envelope],
            has_more: true,
        })
    );
}
#[tokio::test]
async fn ack_to_device_pair_roundtrips_typed_body_and_request_id() {
    let mut h = Harness::new();
    let request_id = devices::new_request_id();
    let frame = h
        .send(&delivery_command(
            request_id.clone(),
            to_device_request::Body::Ack(ToDeviceAck {
                delivery_ids: vec![DELIVERY_ID.into()],
            }),
        ))
        .await;
    assert_ne!(frame.request_id, 0);
    assert_eq!(
        frame.body,
        Some(client_frame::Body::AckToDevice(v5::AckToDevice {
            delivery_ids: vec![DELIVERY_ID.into()],
        }))
    );
    let event = h
        .respond(
            frame.request_id,
            server_frame::Body::AckToDeviceResult(v5::AckToDeviceResult { removed: 1 }),
        )
        .await;
    let (id, body) = expect_delivery_result(event);
    assert_eq!(id, request_id);
    assert_eq!(
        body,
        to_device_reply::Body::Ack(ToDeviceAckReply { removed: 1 })
    );
}
#[tokio::test]
async fn put_blob_pair_roundtrips_typed_body_and_request_id() {
    let mut h = Harness::new();
    let request_id = devices::new_request_id();
    let frame = h
        .send(&blob_command(
            request_id.clone(),
            opaque_blob_request::Body::Put(OpaqueBlobPut {
                key: "olm.account".into(),
                ciphertext: vec![9; 8],
            }),
        ))
        .await;
    assert_ne!(frame.request_id, 0);
    assert_eq!(
        frame.body,
        Some(client_frame::Body::PutBlob(v5::PutBlob {
            key: "olm.account".into(),
            ciphertext: vec![9; 8],
        }))
    );
    let event = h
        .respond(
            frame.request_id,
            server_frame::Body::PutBlobResult(v5::PutBlobResult {
                key: "olm.account".into(),
            }),
        )
        .await;
    let (id, body) = expect_blob_result(event);
    assert_eq!(id, request_id);
    assert_eq!(
        body,
        opaque_blob_reply::Body::Put(OpaqueBlobPutReply {
            key: "olm.account".into(),
        })
    );
}
#[tokio::test]
async fn get_blob_pair_roundtrips_typed_body_and_request_id() {
    let mut h = Harness::new();
    let request_id = devices::new_request_id();
    let frame = h
        .send(&blob_command(
            request_id.clone(),
            opaque_blob_request::Body::Get(OpaqueBlobGet {
                key: ACCOUNT_ID.to_owned(),
            }),
        ))
        .await;
    assert_ne!(frame.request_id, 0);
    assert_eq!(
        frame.body,
        Some(client_frame::Body::GetBlob(v5::GetBlob {
            key: ACCOUNT_ID.into(),
        }))
    );
    let event = h
        .respond(
            frame.request_id,
            server_frame::Body::GetBlobResult(v5::GetBlobResult {
                key: ACCOUNT_ID.into(),
                ciphertext: vec![1, 2, 3],
            }),
        )
        .await;
    let (id, body) = expect_blob_result(event);
    assert_eq!(id, request_id);
    assert_eq!(
        body,
        opaque_blob_reply::Body::Get(OpaqueBlobGetReply {
            key: ACCOUNT_ID.into(),
            ciphertext: vec![1, 2, 3],
        })
    );
}
#[tokio::test]
async fn delete_blob_pair_roundtrips_typed_body_and_request_id() {
    let mut h = Harness::new();
    let request_id = devices::new_request_id();
    let frame = h
        .send(&blob_command(
            request_id.clone(),
            opaque_blob_request::Body::Delete(OpaqueBlobDelete {
                key: "olm.account".into(),
            }),
        ))
        .await;
    assert_ne!(frame.request_id, 0);
    assert_eq!(
        frame.body,
        Some(client_frame::Body::DeleteBlob(v5::DeleteBlob {
            key: "olm.account".into(),
        }))
    );
    let event = h
        .respond(
            frame.request_id,
            server_frame::Body::DeleteBlobResult(v5::DeleteBlobResult {
                key: "olm.account".into(),
                removed: true,
            }),
        )
        .await;
    let (id, body) = expect_blob_result(event);
    assert_eq!(id, request_id);
    assert_eq!(
        body,
        opaque_blob_reply::Body::Delete(OpaqueBlobDeleteReply {
            key: "olm.account".into(),
            removed: true,
        })
    );
}
