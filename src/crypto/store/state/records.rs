//! Serialized snapshot schema and authenticated message records.

use anyhow::{Result, anyhow, ensure};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use vodozemac::{
    Curve25519PublicKey,
    olm::{AccountPickle, SessionPickle},
};
use zeroize::Zeroizing;

/// Authenticated logical direct message. Device fanout preserves `message_id`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct OlmMessage {
    pub message_id: String,
    pub sender_account_id: String,
    pub sender_device_id: String,
    pub recipient_account_id: String,
    pub recipient_device_id: String,
    pub content: String,
    pub timestamp: i64,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(in crate::crypto::store) struct Payload {
    pub(in crate::crypto::store) version: u32,
    #[serde(flatten)]
    pub(in crate::crypto::store) message: OlmMessage,
}

#[derive(Serialize, Deserialize)]
pub(in crate::crypto::store) struct Peer {
    pub(in crate::crypto::store) device: crate::proto::devices::PublicDevice,
    pub(in crate::crypto::store) sessions: Vec<SessionPickle>,
}

#[derive(Serialize, Deserialize)]
pub(in crate::crypto::store) struct Sent {
    pub(in crate::crypto::store) message: OlmMessage,
    pub(in crate::crypto::store) request: crate::proto::devices::ToDeviceRequest,
    pub(in crate::crypto::store) created_at: i64,
    pub(in crate::crypto::store) confirmed: bool,
}

#[derive(Serialize, Deserialize)]
pub(in crate::crypto::store) struct Claim {
    pub(in crate::crypto::store) peer: crate::proto::devices::PublicDevice,
    pub(in crate::crypto::store) request: crate::proto::devices::DeviceRequest,
    pub(in crate::crypto::store) created_at: i64,
}

#[derive(Serialize, Deserialize)]
pub(in crate::crypto::store) struct Delivery {
    pub(in crate::crypto::store) id: String,
    pub(in crate::crypto::store) digest: Vec<u8>,
}

#[derive(Serialize, Deserialize)]
pub(in crate::crypto::store) struct Snapshot {
    pub(in crate::crypto::store) version: u32,
    pub(in crate::crypto::store) device_id: String,
    pub(in crate::crypto::store) account_id: Option<String>,
    pub(in crate::crypto::store) account: AccountPickle,
    pub(in crate::crypto::store) next_prekey: u64,
    pub(in crate::crypto::store) peers: Vec<Peer>,
    pub(in crate::crypto::store) sends: Vec<Sent>,
    pub(in crate::crypto::store) claims: Vec<Claim>,
    pub(in crate::crypto::store) deliveries: Vec<Delivery>,
    pub(in crate::crypto::store) history: Vec<OlmMessage>,
    /// Highest effective retry time whose observation was durably checkpointed.
    #[serde(default)]
    pub(in crate::crypto::store) retry_high_water: i64,
}

pub(in crate::crypto::store) fn copy<T: Serialize + DeserializeOwned>(value: &T) -> Result<T> {
    let bytes = Zeroizing::new(serde_json::to_vec(value)?);
    Ok(serde_json::from_slice(&bytes)?)
}

pub(in crate::crypto::store) fn curve(bytes: &[u8]) -> Result<Curve25519PublicKey> {
    let array: [u8; 32] = bytes
        .try_into()
        .map_err(|_| anyhow!("invalid Curve25519 key length"))?;
    Ok(Curve25519PublicKey::from(array))
}

pub(in crate::crypto::store) fn uuid(text: &str) -> Result<()> {
    ensure!(
        uuid::Uuid::parse_str(text).is_ok_and(|u| u.hyphenated().to_string() == text),
        "invalid canonical UUID"
    );
    Ok(())
}

pub(in crate::crypto::store) fn same_logical(a: &OlmMessage, b: &OlmMessage) -> bool {
    a.message_id == b.message_id
        && a.sender_account_id == b.sender_account_id
        && a.sender_device_id == b.sender_device_id
        && a.recipient_account_id == b.recipient_account_id
        && a.content == b.content
        && a.timestamp == b.timestamp
}
