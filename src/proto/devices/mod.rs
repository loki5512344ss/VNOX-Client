//! Client-local device, delivery and blob model.
//!
//! Persisted Olm state and the UI/network boundary keep these shapes; protocol
//! frames use the typed LNEx v5 bodies and correlate by the frame `request_id`.

mod model_delivery;
mod model_device;

pub use model_delivery::*;
pub use model_device::*;

use crate::proto::v5;

/// Generate a canonical UUID whose 64-bit value fits a v5 frame `request_id`.
pub fn new_request_id() -> String {
    let mut value = 0u64;
    while value == 0 {
        value = rand::random();
    }
    uuid::Uuid::from_u128(u128::from(value)).to_string()
}

/// Derive the wire frame request id from a durable canonical request UUID.
pub fn frame_request_id(request_id: &str) -> Option<u64> {
    let parsed = uuid::Uuid::parse_str(request_id).ok()?;
    let value = parsed.as_u128();
    let folded = (value as u64) ^ ((value >> 64) as u64);
    (folded != 0).then_some(folded)
}

/// Canonical v5 error value for a client-side validation or capability refusal.
pub fn local_error(code: v5::ErrorCode, message: &str) -> v5::Error {
    v5::Error {
        code: code as i32,
        message: message.chars().take(256).collect(),
        retry_after_ms: 0,
        protocol_min: 0,
        protocol_max: 0,
    }
}
