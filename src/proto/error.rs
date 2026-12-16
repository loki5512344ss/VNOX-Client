//! Client-side interpretation of LNEx v5 errors: branch only on `ErrorCode`.

use super::v5::{self, ErrorCode};

pub fn code(error: &v5::Error) -> ErrorCode {
    v5::codes::error_code_or_internal(error.code)
}

pub fn unsupported_version_message(protocol_min: u32, protocol_max: u32) -> String {
    format!(
        "Unsupported LNEx protocol version: update the client or the server (supported protocol range {protocol_min}..={protocol_max})"
    )
}

/// Human-readable text for an error. The server `message` is never parsed or used to branch.
pub fn display_message(error: &v5::Error) -> String {
    match code(error) {
        ErrorCode::UnsupportedVersion => {
            unsupported_version_message(error.protocol_min, error.protocol_max)
        }
        _ if !error.message.is_empty() => error.message.clone(),
        other => format!("server returned {other:?}"),
    }
}

/// A normalized v5 error with an unknown wire code mapped to `INTERNAL`.
pub fn normalize(error: &v5::Error) -> v5::Error {
    v5::Error {
        code: code(error) as i32,
        message: display_message(error),
        retry_after_ms: error.retry_after_ms,
        protocol_min: error.protocol_min,
        protocol_max: error.protocol_max,
    }
}
