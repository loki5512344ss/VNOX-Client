//! Explicit, bounded local microphone monitoring. No network or voice-session access.
mod buffering;
mod runtime;
mod streams;

pub use runtime::MicrophoneTest;

#[cfg(test)]
mod tests {
    include!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/unit/audio__microphone_test__tests.rs"
    ));
}
