mod sources;

pub use sources::{audio_sources, parse_audio_sources, validate_audio_choice};

#[cfg(all(target_os = "linux", feature = "screen-capture"))]
mod portal;
#[cfg(all(target_os = "linux", feature = "screen-capture"))]
mod session;

#[cfg(all(target_os = "linux", feature = "screen-capture"))]
pub use session::{CaptureFeed, CaptureSession, check_backend};

#[cfg(all(target_os = "linux", feature = "screen-capture"))]
mod pipeline;
#[cfg(all(target_os = "linux", feature = "screen-capture"))]
pub(in crate::media) use pipeline::copy_video;
