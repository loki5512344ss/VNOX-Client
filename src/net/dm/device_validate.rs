//! Bounded client validation for device, delivery, blob and media bodies.
use super::device_wire::PendingKind;
use crate::proto::devices;
use crate::proto::types::NetCommand;
use crate::proto::v5::{self, client_frame::Body as Out};
use prost::Message;

const OLM_ALGORITHM: &str = "ln.encryption.olm.v1";

pub(crate) fn valid_uuid(value: &str) -> bool {
    value.len() == 36
        && uuid::Uuid::parse_str(value).is_ok_and(|id| id.hyphenated().to_string() == value)
}

fn valid_device_id(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

fn valid_key_id(value: &str) -> bool {
    value.len() <= 19
        && !value.starts_with('0')
        && value.bytes().all(|b| b.is_ascii_digit())
        && value.parse::<i64>().is_ok_and(|id| id > 0)
}

fn valid_blob_key(value: &str) -> bool {
    (1..=64).contains(&value.len())
        && (value.as_bytes()[0].is_ascii_lowercase() || value.as_bytes()[0].is_ascii_digit())
        && value
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"._-".contains(&b))
}

pub(crate) fn command_body(command: &NetCommand) -> Option<(Option<Out>, PendingKind)> {
    match command {
        NetCommand::DeviceRequest(request) => {
            let kind = PendingKind::Device(request.request_id.clone());
            Some((device_body(request), kind))
        }
        NetCommand::ToDeviceRequest(request) => {
            let kind = PendingKind::Delivery(request.request_id.clone());
            Some((delivery_body(request), kind))
        }
        NetCommand::OpaqueBlobRequest(request) => {
            let kind = PendingKind::Blob(request.request_id.clone());
            Some((blob_body(request), kind))
        }
        NetCommand::GetMediaSession { channel_id } => Some((
            Some(Out::GetMediaSession(v5::GetMediaSession {
                channel_id: channel_id.clone(),
            })),
            PendingKind::MediaSession,
        )),
        _ => None,
    }
}

fn device_body(request: &devices::DeviceRequest) -> Option<Out> {
    use devices::device_request::Body;
    match request.body.as_ref()? {
        Body::Register(v) => Some(Out::RegisterDevice(v5::RegisterDevice {
            bundle: v.bundle.as_ref().map(|b| v5::DeviceBundle {
                identity_ed25519: b.identity_ed25519.clone(),
                identity_curve25519: b.identity_curve25519.clone(),
            }),
        })),
        Body::List(v) => Some(Out::ListDevices(v5::ListDevices {
            account_id: v.account_id.clone(),
        })),
        Body::PublishPrekeys(v) => Some(Out::PublishPrekeys(v5::PublishPrekeys {
            prekeys: v
                .prekeys
                .iter()
                .map(|key| v5::PublicPrekey {
                    key_id: key.key_id.clone(),
                    key: key.key.clone(),
                })
                .collect(),
        })),
        Body::ClaimPrekey(v) => Some(Out::ClaimPrekey(v5::ClaimPrekey {
            account_id: v.account_id.clone(),
            device_id: v.device_id.clone(),
        })),
        Body::PrekeyCount(_) => Some(Out::CountPrekeys(v5::CountPrekeys {})),
    }
}

fn delivery_body(request: &devices::ToDeviceRequest) -> Option<Out> {
    use devices::to_device_request::Body;
    match request.body.as_ref()? {
        Body::Send(v) => Some(Out::SendToDevice(v5::SendToDevice {
            recipient_account_id: v.recipient_account_id.clone(),
            recipient_device_id: v.recipient_device_id.clone(),
            algorithm: v.algorithm.clone(),
            message_type: v.message_type,
            ciphertext: v.ciphertext.clone(),
        })),
        Body::Pull(v) => Some(Out::PullToDevice(v5::PullToDevice { limit: v.limit })),
        Body::Ack(v) => Some(Out::AckToDevice(v5::AckToDevice {
            delivery_ids: v.delivery_ids.clone(),
        })),
    }
}

fn blob_body(request: &devices::OpaqueBlobRequest) -> Option<Out> {
    use devices::opaque_blob_request::Body;
    match request.body.as_ref()? {
        Body::Put(v) => Some(Out::PutBlob(v5::PutBlob {
            key: v.key.clone(),
            ciphertext: v.ciphertext.clone(),
        })),
        Body::Get(v) => Some(Out::GetBlob(v5::GetBlob { key: v.key.clone() })),
        Body::Delete(v) => Some(Out::DeleteBlob(v5::DeleteBlob { key: v.key.clone() })),
    }
}

pub(crate) fn valid_body(body: &Out) -> bool {
    match body {
        Out::RegisterDevice(v) => {
            v.bundle.as_ref().is_some_and(|bundle| {
                bundle.identity_ed25519.len() == 32
                    && bundle.identity_curve25519.len() == 32
                    && bundle.encoded_len() <= 256
            }) && v.encoded_len() <= 32 * 1024
        }
        Out::ListDevices(v) => valid_uuid(&v.account_id) && v.encoded_len() <= 32 * 1024,
        Out::ClaimPrekey(v) => {
            valid_uuid(&v.account_id)
                && valid_device_id(&v.device_id)
                && v.encoded_len() <= 32 * 1024
        }
        Out::CountPrekeys(v) => v.encoded_len() <= 32 * 1024,
        Out::PublishPrekeys(v) => {
            if !(1..=100).contains(&v.prekeys.len()) || v.encoded_len() > 32 * 1024 {
                return false;
            }
            let mut previous = 0i64;
            let mut keys = std::collections::HashSet::with_capacity(v.prekeys.len());
            v.prekeys.iter().all(|key| {
                if !valid_key_id(&key.key_id)
                    || key.key.len() != 32
                    || !keys.insert(key.key.as_slice())
                {
                    return false;
                }
                let Ok(id) = key.key_id.parse::<i64>() else {
                    return false;
                };
                let increasing = id > previous;
                previous = id;
                increasing
            })
        }
        Out::SendToDevice(v) => {
            valid_uuid(&v.recipient_account_id)
                && valid_device_id(&v.recipient_device_id)
                && v.algorithm == OLM_ALGORITHM
                && v.message_type <= 1
                && (1..=16_384).contains(&v.ciphertext.len())
                && v.encoded_len() <= 24 * 1024
        }
        Out::PullToDevice(v) => (1..=16).contains(&v.limit) && v.encoded_len() <= 24 * 1024,
        Out::AckToDevice(v) => {
            if !(1..=64).contains(&v.delivery_ids.len()) || v.encoded_len() > 24 * 1024 {
                return false;
            }
            let mut ids = std::collections::HashSet::with_capacity(v.delivery_ids.len());
            v.delivery_ids
                .iter()
                .all(|id| valid_uuid(id) && ids.insert(id))
        }
        Out::PutBlob(v) => {
            valid_blob_key(&v.key)
                && (1..=65_536).contains(&v.ciphertext.len())
                && v.encoded_len() <= 68 * 1024
        }
        Out::GetBlob(v) => valid_blob_key(&v.key) && v.encoded_len() <= 68 * 1024,
        Out::DeleteBlob(v) => valid_blob_key(&v.key) && v.encoded_len() <= 68 * 1024,
        Out::GetMediaSession(v) => !v.channel_id.is_empty() && v.channel_id.len() <= 128,
        _ => false,
    }
}
