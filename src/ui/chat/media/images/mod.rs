pub const MAX_ENCODED_BYTES: usize = 3 * 1024 * 1024;
pub const MAX_REMOTE_ENCODED_BYTES: usize = 16 * 1024 * 1024;
pub const MAX_RGBA_BYTES: usize = 64 * 1024 * 1024;
const MAX_SOURCE_PIXELS: u64 = 128 * 1024 * 1024;
const GIF_PREVIEW_SIDE: u32 = 384;
const MAX_PIXELS: u64 = 4 * 1024 * 1024;
const MAX_SIDE: u32 = 4096;
const MAX_FRAMES: usize = 120;

mod decode;
mod messages;
mod remote;
#[cfg(test)]
use decode::dimensions;
pub use decode::{DecodedImage, clipboard_image, decode, encode_clipboard_png};
pub use messages::describe;
pub use remote::{fetch, image_url};
#[cfg(test)]
use remote::{public_ip, validate_url};

#[cfg(test)]
#[path = "../../../../../tests/unit/ui__chat_images__tests.rs"]
mod tests;

#[cfg(test)]
#[path = "../../../../../tests/unit/ui__chat_images__test_support.rs"]
pub(crate) mod test_support;

#[cfg(test)]
use messages::{KNOWN_ERRORS, PROCESSING_FAILED, SERVER_RETURNED};
