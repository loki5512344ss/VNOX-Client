pub(super) const IMAGE_DIMENSIONS: &str = "Image dimensions exceed the 4096 px / 4 megapixel limit";
pub(super) const IMAGE_TOO_LARGE_ENCODED: &str = "Image must be no larger than 16 MiB";
pub(super) const UNSUPPORTED_IMAGE: &str = "Unsupported image";
pub(super) const USE_SUPPORTED_FORMAT: &str = "Use PNG, JPEG, WebP or GIF";
pub(super) const INVALID_IMAGE_HEADER: &str = "Invalid image header";
pub(super) const GIF_LIMIT: &str =
    "GIF exceeds the animation limit (120 frames / 64 MiB preview / 128 megapixels decoded)";
pub(super) const INVALID_GIF_FRAME: &str = "Invalid GIF frame";
pub(super) const GIF_NO_FRAMES: &str = "GIF has no frames";
pub(super) const INVALID_IMAGE_DATA: &str = "Invalid image data";
pub(super) const ONLY_PUBLIC_HTTPS: &str = "Only public HTTPS image URLs on port 443 are allowed";
pub(super) const PRIVATE_ADDRESS_BLOCKED: &str = "Private or reserved image address is blocked";
pub(super) const DOWNLOAD_TIMED_OUT: &str = "Image download timed out";
pub(super) const INVALID_IMAGE_URL: &str = "Invalid image URL";
pub(super) const URL_NO_HOSTNAME: &str = "Image URL has no hostname";
pub(super) const DNS_TIMED_OUT: &str = "Image DNS lookup timed out";
pub(super) const TOO_MANY_REDIRECTS: &str = "Too many image redirects";
pub(super) const REDIRECT_NO_LOCATION: &str = "Image redirect has no location";
pub(super) const INVALID_REDIRECT: &str = "Invalid image redirect";
pub(super) const IMAGE_EXCEEDS_LIMIT: &str = "Image exceeds 16 MiB";
pub(super) const RESPONSE_EMPTY: &str = "Image response is empty";
pub(super) const CANNOT_OPEN_CLIPBOARD: &str = "Cannot open clipboard";
pub(super) const CLIPBOARD_NO_IMAGE: &str = "Clipboard has no image";
pub(super) const INVALID_CLIPBOARD_DATA: &str = "Invalid clipboard image data";
pub(super) const CLIPBOARD_TOO_LARGE: &str =
    "Clipboard image exceeds 3 MiB; choose a smaller image";

/// Every static failure above, so a failure can be rendered in the active language.
pub(super) const PROCESSING_FAILED: &str = "Could not process the image: {detail}";
pub(super) const KNOWN_ERRORS: &[&str] = &[
    IMAGE_DIMENSIONS,
    IMAGE_TOO_LARGE_ENCODED,
    UNSUPPORTED_IMAGE,
    USE_SUPPORTED_FORMAT,
    INVALID_IMAGE_HEADER,
    GIF_LIMIT,
    INVALID_GIF_FRAME,
    GIF_NO_FRAMES,
    INVALID_IMAGE_DATA,
    ONLY_PUBLIC_HTTPS,
    PRIVATE_ADDRESS_BLOCKED,
    DOWNLOAD_TIMED_OUT,
    INVALID_IMAGE_URL,
    URL_NO_HOSTNAME,
    DNS_TIMED_OUT,
    TOO_MANY_REDIRECTS,
    REDIRECT_NO_LOCATION,
    INVALID_REDIRECT,
    IMAGE_EXCEEDS_LIMIT,
    RESPONSE_EMPTY,
    CANNOT_OPEN_CLIPBOARD,
    CLIPBOARD_NO_IMAGE,
    INVALID_CLIPBOARD_DATA,
    CLIPBOARD_TOO_LARGE,
];

/// Source message for a non-success image HTTP status.
pub const SERVER_RETURNED: &str = "Image server returned {status}";

/// Non-success HTTP status; kept typed so its message can be translated at display time.
#[derive(Debug)]
pub(super) struct ServerStatus(pub(super) String);
impl std::fmt::Display for ServerStatus {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&crate::ui::i18n::format_in(
            crate::ui::i18n::Language::English,
            SERVER_RETURNED,
            &[("status", self.0.clone())],
        ))
    }
}
impl std::error::Error for ServerStatus {}

/// Map a failure to its semantic message; unknown (library) errors stay raw.
pub fn describe(error: &anyhow::Error) -> crate::ui::i18n::Message {
    use crate::ui::i18n::Message;
    if let Some(status) = error.downcast_ref::<ServerStatus>() {
        return Message::with(SERVER_RETURNED, vec![("status", status.0.clone())]);
    }
    let text = error.to_string();
    match KNOWN_ERRORS.iter().find(|known| **known == text) {
        Some(known) => Message::from(*known),
        // Library errors have no source string: the frame is translated, the detail stays as is.
        None => Message::with(PROCESSING_FAILED, vec![("detail", text)]),
    }
}
