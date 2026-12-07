//! Capability-gated LNEx Phase 1 requests. Correlation uses caller-owned request UUIDs.
use crate::proto::{
    framing,
    payloads::{
        PID_DEVICE_REQUEST, PID_DEVICE_RESULT, PID_OPAQUE_BLOB_REQUEST, PID_OPAQUE_BLOB_RESULT,
        PID_TO_DEVICE_REQUEST, PID_TO_DEVICE_RESULT,
    },
    types::{NetCommand, NetEvent},
    wire,
};
use prost::Message;
use tokio::sync::mpsc;

const MAX_RESPONSE: usize = 1_048_576;
const OLM_ALGORITHM: &str = "ln.encryption.olm.v1";

/// Validate and send one typed Phase 1 command, preserving the caller's request ID.
/// Unsupported/invalid requests produce a matching local result and no wire bytes.
/// Transport failures propagate; durable retry and response correlation belong to the caller.
pub async fn write_command(
    negotiated: bool,
    stream: &mut (impl tokio::io::AsyncWrite + Unpin),
    seq: &mut u32,
    command: &NetCommand,
    events: &mpsc::Sender<NetEvent>,
) -> anyhow::Result<()> {
    let (request_id, valid) = match command {
        NetCommand::DeviceRequest(request) => (&request.request_id, valid_device(request)),
        NetCommand::ToDeviceRequest(request) => (&request.request_id, valid_to_device(request)),
        NetCommand::OpaqueBlobRequest(request) => (&request.request_id, valid_blob(request)),
        _ => anyhow::bail!("expected Phase 1 command"),
    };
    let error = if !negotiated {
        Some((
            wire::Phase1ErrorCode::CapabilityRequired,
            "gateway does not support LNEx Phase 1",
        ))
    } else if !valid {
        Some((
            wire::Phase1ErrorCode::InvalidRequest,
            "invalid Phase 1 request",
        ))
    } else {
        None
    };
    if let Some((code, message)) = error {
        let request_id = if valid_uuid(request_id) {
            request_id.clone()
        } else {
            String::new()
        };
        let error = wire::Phase1Error {
            code: code as i32,
            message: message.into(),
        };
        let event = match command {
            NetCommand::DeviceRequest(_) => NetEvent::DeviceResult(wire::DeviceResult {
                request_id,
                outcome: Some(wire::device_result::Outcome::Error(error)),
            }),
            NetCommand::ToDeviceRequest(_) => NetEvent::ToDeviceResult(wire::ToDeviceResult {
                request_id,
                outcome: Some(wire::to_device_result::Outcome::Error(error)),
            }),
            NetCommand::OpaqueBlobRequest(_) => {
                NetEvent::OpaqueBlobResult(wire::OpaqueBlobResult {
                    request_id,
                    outcome: Some(wire::opaque_blob_result::Outcome::Error(error)),
                })
            }
            _ => unreachable!(),
        };
        let _ = events.send(event).await;
        return Ok(());
    }
    let (pid, payload) = match command {
        NetCommand::DeviceRequest(request) => (PID_DEVICE_REQUEST, wire::encode(request)?),
        NetCommand::ToDeviceRequest(request) => (PID_TO_DEVICE_REQUEST, wire::encode(request)?),
        NetCommand::OpaqueBlobRequest(request) => (PID_OPAQUE_BLOB_REQUEST, wire::encode(request)?),
        _ => unreachable!(),
    };
    framing::write(stream, pid, seq, &payload).await
}

/// Return whether this is a Phase 1 result; unnegotiated results are ignored before decode.
pub(crate) async fn incoming(
    negotiated: bool,
    pid: u16,
    payload: &[u8],
    events: &mpsc::Sender<NetEvent>,
) -> anyhow::Result<bool> {
    if !matches!(
        pid,
        PID_DEVICE_RESULT | PID_TO_DEVICE_RESULT | PID_OPAQUE_BLOB_RESULT
    ) {
        return Ok(false);
    }
    if !negotiated {
        return Ok(true);
    }
    anyhow::ensure!(
        payload.len() <= MAX_RESPONSE,
        "Phase 1 response exceeds byte limit"
    );
    let event = match pid {
        PID_DEVICE_RESULT => NetEvent::DeviceResult(wire::decode(payload)?),
        PID_TO_DEVICE_RESULT => NetEvent::ToDeviceResult(wire::decode(payload)?),
        PID_OPAQUE_BLOB_RESULT => NetEvent::OpaqueBlobResult(wire::decode(payload)?),
        _ => unreachable!(),
    };
    let _ = events.send(event).await;
    Ok(true)
}

fn valid_uuid(value: &str) -> bool {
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

fn valid_device(request: &wire::DeviceRequest) -> bool {
    use wire::device_request::Body;
    if !valid_uuid(&request.request_id) {
        return false;
    }
    let valid = match &request.body {
        Some(Body::Register(register)) => register.bundle.as_ref().is_some_and(|bundle| {
            bundle.identity_ed25519.len() == 32
                && bundle.identity_curve25519.len() == 32
                && bundle.encoded_len() <= 256
        }),
        Some(Body::List(list)) => valid_uuid(&list.account_id),
        Some(Body::ClaimPrekey(claim)) => {
            valid_uuid(&claim.account_id) && valid_device_id(&claim.device_id)
        }
        Some(Body::PrekeyCount(_)) => true,
        Some(Body::PublishPrekeys(publish)) => {
            if !(1..=100).contains(&publish.prekeys.len()) {
                return false;
            }
            let mut previous = 0;
            let mut keys = std::collections::HashSet::with_capacity(publish.prekeys.len());
            publish.prekeys.iter().all(|key| {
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
        None => false,
    };
    valid && request.encoded_len() <= 32 * 1024
}

fn valid_to_device(request: &wire::ToDeviceRequest) -> bool {
    use wire::to_device_request::Body;
    if !valid_uuid(&request.request_id) {
        return false;
    }
    let valid = match &request.body {
        Some(Body::Send(send)) => {
            valid_uuid(&send.recipient_account_id)
                && valid_device_id(&send.recipient_device_id)
                && send.algorithm == OLM_ALGORITHM
                && send.message_type <= 1
                && (1..=16_384).contains(&send.ciphertext.len())
        }
        Some(Body::Pull(pull)) => (1..=16).contains(&pull.limit),
        Some(Body::Ack(ack)) => {
            if !(1..=64).contains(&ack.delivery_ids.len()) {
                return false;
            }
            let mut ids = std::collections::HashSet::with_capacity(ack.delivery_ids.len());
            ack.delivery_ids
                .iter()
                .all(|id| valid_uuid(id) && ids.insert(id))
        }
        None => false,
    };
    valid && request.encoded_len() <= 24 * 1024
}

fn valid_blob_key(value: &str) -> bool {
    (1..=64).contains(&value.len())
        && (value.as_bytes()[0].is_ascii_lowercase() || value.as_bytes()[0].is_ascii_digit())
        && value
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"._-".contains(&b))
}

fn valid_blob(request: &wire::OpaqueBlobRequest) -> bool {
    use wire::opaque_blob_request::Body;
    if !valid_uuid(&request.request_id) {
        return false;
    }
    let valid = match &request.body {
        Some(Body::Put(put)) => {
            valid_blob_key(&put.key) && (1..=65_536).contains(&put.ciphertext.len())
        }
        Some(Body::Get(get)) => valid_blob_key(&get.key),
        Some(Body::Delete(delete)) => valid_blob_key(&delete.key),
        None => false,
    };
    valid && request.encoded_len() <= 68 * 1024
}

#[cfg(test)]
#[path = "../../../tests/unit/net/phase1/tests/mod.rs"]
mod tests;
