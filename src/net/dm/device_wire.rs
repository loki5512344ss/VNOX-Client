//! Conversion between the client model and LNEx v5 result/error bodies.
use crate::proto::{
    devices::{
        self, DeviceReply, DeviceResult, OpaqueBlobReply, OpaqueBlobResult, ToDeviceReply,
        ToDeviceResult, device_reply, device_result, envelope_from_v5, opaque_blob_reply,
        opaque_blob_result, prekey_from_v5, public_device_from_v5, to_device_reply,
        to_device_result,
    },
    types::NetEvent,
    v5::{self, server_frame::Body as In},
};

pub(crate) enum PendingKind {
    Device(String),
    Delivery(String),
    Blob(String),
    MediaSession,
}

impl PendingKind {
    pub(crate) fn request_id(&self) -> Option<&str> {
        match self {
            Self::Device(id) | Self::Delivery(id) | Self::Blob(id) => Some(id),
            Self::MediaSession => None,
        }
    }
}

pub(crate) fn error_event(kind: &PendingKind, error: v5::Error) -> NetEvent {
    let normalized = normalize_error(error);
    let result_id = kind.request_id().unwrap_or_default().to_owned();
    match kind {
        PendingKind::Device(_) => NetEvent::DeviceResult(DeviceResult {
            request_id: result_id,
            outcome: Some(device_result::Outcome::Error(normalized)),
        }),
        PendingKind::Delivery(_) => NetEvent::ToDeviceResult(ToDeviceResult {
            request_id: result_id,
            outcome: Some(to_device_result::Outcome::Error(normalized)),
        }),
        PendingKind::Blob(_) => NetEvent::OpaqueBlobResult(OpaqueBlobResult {
            request_id: result_id,
            outcome: Some(opaque_blob_result::Outcome::Error(normalized)),
        }),
        PendingKind::MediaSession => NetEvent::MediaSessionResult(Err(normalized)),
    }
}

pub(crate) fn normalize_error(error: v5::Error) -> v5::Error {
    let code = v5::codes::error_code_or_internal(error.code);
    v5::Error {
        code: code as i32,
        ..error
    }
}

pub(crate) fn result_event(kind: &PendingKind, body: In) -> Option<NetEvent> {
    let request_id = kind.request_id().unwrap_or_default().to_owned();
    match (kind, body) {
        (PendingKind::Device(_), In::RegisterDeviceResult(v5::RegisterDeviceResult { device })) => {
            Some(NetEvent::DeviceResult(result(
                request_id,
                DeviceReply {
                    body: Some(device_reply::Body::Register(devices::DeviceRegisterReply {
                        device: device.map(public_device_from_v5),
                    })),
                },
            )))
        }
        (PendingKind::Device(_), In::ListDevicesResult(v5::ListDevicesResult { devices })) => {
            Some(NetEvent::DeviceResult(result(
                request_id,
                DeviceReply {
                    body: Some(device_reply::Body::List(devices::DeviceListReply {
                        devices: devices.into_iter().map(public_device_from_v5).collect(),
                    })),
                },
            )))
        }
        (
            PendingKind::Device(_),
            In::PublishPrekeysResult(v5::PublishPrekeysResult { available }),
        ) => Some(NetEvent::DeviceResult(result(
            request_id,
            DeviceReply {
                body: Some(device_reply::Body::PublishPrekeys(
                    devices::DevicePublishPrekeysReply { available },
                )),
            },
        ))),
        (
            PendingKind::Device(_),
            In::ClaimPrekeyResult(v5::ClaimPrekeyResult { device, prekey }),
        ) => Some(NetEvent::DeviceResult(result(
            request_id,
            DeviceReply {
                body: Some(device_reply::Body::ClaimPrekey(
                    devices::DeviceClaimPrekeyReply {
                        device: device.map(public_device_from_v5),
                        prekey: prekey.map(prekey_from_v5),
                    },
                )),
            },
        ))),
        (PendingKind::Device(_), In::CountPrekeysResult(v5::CountPrekeysResult { available })) => {
            Some(NetEvent::DeviceResult(result(
                request_id,
                DeviceReply {
                    body: Some(device_reply::Body::PrekeyCount(
                        devices::DevicePrekeyCountReply { available },
                    )),
                },
            )))
        }
        (
            PendingKind::Delivery(_),
            In::SendToDeviceResult(v5::SendToDeviceResult {
                delivery_id,
                ordinal,
            }),
        ) => Some(NetEvent::ToDeviceResult(delivery_result(
            request_id,
            ToDeviceReply {
                body: Some(to_device_reply::Body::Send(devices::ToDeviceSendReply {
                    delivery_id,
                    ordinal,
                })),
            },
        ))),
        (
            PendingKind::Delivery(_),
            In::PullToDeviceResult(v5::PullToDeviceResult { messages, has_more }),
        ) => Some(NetEvent::ToDeviceResult(delivery_result(
            request_id,
            ToDeviceReply {
                body: Some(to_device_reply::Body::Pull(devices::ToDevicePullReply {
                    messages: messages.into_iter().map(envelope_from_v5).collect(),
                    has_more,
                })),
            },
        ))),
        (PendingKind::Delivery(_), In::AckToDeviceResult(v5::AckToDeviceResult { removed })) => {
            Some(NetEvent::ToDeviceResult(delivery_result(
                request_id,
                ToDeviceReply {
                    body: Some(to_device_reply::Body::Ack(devices::ToDeviceAckReply {
                        removed,
                    })),
                },
            )))
        }
        (PendingKind::Blob(_), In::PutBlobResult(v5::PutBlobResult { key })) => {
            Some(NetEvent::OpaqueBlobResult(blob_result(
                request_id,
                OpaqueBlobReply {
                    body: Some(opaque_blob_reply::Body::Put(devices::OpaqueBlobPutReply {
                        key,
                    })),
                },
            )))
        }
        (PendingKind::Blob(_), In::GetBlobResult(v5::GetBlobResult { key, ciphertext })) => {
            Some(NetEvent::OpaqueBlobResult(blob_result(
                request_id,
                OpaqueBlobReply {
                    body: Some(opaque_blob_reply::Body::Get(devices::OpaqueBlobGetReply {
                        key,
                        ciphertext,
                    })),
                },
            )))
        }
        (PendingKind::Blob(_), In::DeleteBlobResult(v5::DeleteBlobResult { key, removed })) => {
            Some(NetEvent::OpaqueBlobResult(blob_result(
                request_id,
                OpaqueBlobReply {
                    body: Some(opaque_blob_reply::Body::Delete(
                        devices::OpaqueBlobDeleteReply { key, removed },
                    )),
                },
            )))
        }
        (PendingKind::MediaSession, In::MediaSession(session)) => {
            Some(NetEvent::MediaSessionResult(Ok(session)))
        }
        _ => None,
    }
}

fn result(request_id: String, reply: DeviceReply) -> DeviceResult {
    DeviceResult {
        request_id,
        outcome: Some(device_result::Outcome::Result(reply)),
    }
}

fn delivery_result(request_id: String, reply: ToDeviceReply) -> ToDeviceResult {
    ToDeviceResult {
        request_id,
        outcome: Some(to_device_result::Outcome::Result(reply)),
    }
}

fn blob_result(request_id: String, reply: OpaqueBlobReply) -> OpaqueBlobResult {
    OpaqueBlobResult {
        request_id,
        outcome: Some(opaque_blob_result::Outcome::Result(reply)),
    }
}
