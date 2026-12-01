//! User-consented local screen preview and explicitly selected application audio.
//!
//! Microphone capture remains owned by the voice pipeline. These types never
//! substitute a system monitor for an unavailable application stream.
mod policy;
mod sources;

pub use policy::{AudioChoice, AudioFrame, AudioKind, AudioSource, CaptureOptions, VideoFrame};
pub use sources::{audio_sources, parse_audio_sources, validate_audio_choice};

#[cfg(all(target_os = "linux", feature = "screen-capture"))]
mod capture;
#[cfg(all(target_os = "linux", feature = "screen-capture"))]
mod portal;

#[cfg(all(target_os = "linux", feature = "screen-capture"))]
pub use capture::{CaptureFeed, CaptureSession, check_backend};

/// User-visible reason when this build cannot open a native screen preview.
pub fn unavailable_reason() -> Option<&'static str> {
    #[cfg(all(target_os = "linux", feature = "screen-capture"))]
    {
        None
    }
    #[cfg(not(all(target_os = "linux", feature = "screen-capture")))]
    {
        Some(
            "Native capture requires a Linux build with the screen-capture feature. Other platform adapters are not implemented yet.",
        )
    }
}

#[cfg(all(target_os = "linux", feature = "screen-capture"))]
pub mod broadcast;
#[cfg(all(target_os = "linux", feature = "screen-capture"))]
pub mod peer;

#[cfg(all(test, target_os = "linux", feature = "screen-capture"))]
mod gateway_tests {
    include!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/unit/media__gateway_tests.rs"
    ));
}
