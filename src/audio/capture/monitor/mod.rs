//! Explicit, bounded local microphone monitoring. No network or voice-session access.
mod buffering;
mod runtime;
mod streams;

pub use runtime::MicrophoneTest;

#[cfg(test)]
#[path = "../../../../tests/unit/audio/microphone_test/tests.rs"]
mod tests;
