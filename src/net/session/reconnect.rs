use std::time::Duration;

/// Max delay between reconnect attempts.
pub const MAX_BACKOFF_SECS: u64 = 30;

/// Exponential backoff after a failed session (1s, 2s, 4s, … capped at 30s).
pub fn backoff_delay(failure_count: u32) -> Duration {
    let shift = failure_count.min(5);
    let secs = (1u64 << shift).min(MAX_BACKOFF_SECS);
    Duration::from_secs(secs)
}

#[cfg(test)]
mod tests {
    include!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/unit/net__session__reconnect__tests.rs"
    ));
}
