//! Bounded chat image decoding and public HTTPS image downloads.
//!
//! Decoding and clipboard reads belong on a blocking worker, never the UI thread.
use std::{io::Cursor, net::IpAddr, time::Duration};

use anyhow::{Context, Result, bail, ensure};
use image::{AnimationDecoder, ImageDecoder, ImageEncoder, ImageFormat};

pub const MAX_ENCODED_BYTES: usize = 3 * 1024 * 1024;
pub const MAX_REMOTE_ENCODED_BYTES: usize = 16 * 1024 * 1024;
pub const MAX_RGBA_BYTES: usize = 64 * 1024 * 1024;
const MAX_SOURCE_PIXELS: u64 = 128 * 1024 * 1024;
const GIF_PREVIEW_SIDE: u32 = 384;
const MAX_PIXELS: u64 = 4 * 1024 * 1024;
const MAX_SIDE: u32 = 4096;
const MAX_FRAMES: usize = 120;

const IMAGE_DIMENSIONS: &str = "Image dimensions exceed the 4096 px / 4 megapixel limit";
const IMAGE_TOO_LARGE_ENCODED: &str = "Image must be no larger than 16 MiB";
const UNSUPPORTED_IMAGE: &str = "Unsupported image";
const USE_SUPPORTED_FORMAT: &str = "Use PNG, JPEG, WebP or GIF";
const INVALID_IMAGE_HEADER: &str = "Invalid image header";
const GIF_LIMIT: &str =
    "GIF exceeds the animation limit (120 frames / 64 MiB preview / 128 megapixels decoded)";
const INVALID_GIF_FRAME: &str = "Invalid GIF frame";
const GIF_NO_FRAMES: &str = "GIF has no frames";
const INVALID_IMAGE_DATA: &str = "Invalid image data";
const ONLY_PUBLIC_HTTPS: &str = "Only public HTTPS image URLs on port 443 are allowed";
const PRIVATE_ADDRESS_BLOCKED: &str = "Private or reserved image address is blocked";
const DOWNLOAD_TIMED_OUT: &str = "Image download timed out";
const INVALID_IMAGE_URL: &str = "Invalid image URL";
const URL_NO_HOSTNAME: &str = "Image URL has no hostname";
const DNS_TIMED_OUT: &str = "Image DNS lookup timed out";
const TOO_MANY_REDIRECTS: &str = "Too many image redirects";
const REDIRECT_NO_LOCATION: &str = "Image redirect has no location";
const INVALID_REDIRECT: &str = "Invalid image redirect";
const IMAGE_EXCEEDS_LIMIT: &str = "Image exceeds 16 MiB";
const RESPONSE_EMPTY: &str = "Image response is empty";
const CANNOT_OPEN_CLIPBOARD: &str = "Cannot open clipboard";
const CLIPBOARD_NO_IMAGE: &str = "Clipboard has no image";
const INVALID_CLIPBOARD_DATA: &str = "Invalid clipboard image data";
const CLIPBOARD_TOO_LARGE: &str = "Clipboard image exceeds 3 MiB; choose a smaller image";

/// Every static failure above, so a failure can be rendered in the active language.
const PROCESSING_FAILED: &str = "Could not process the image: {detail}";
const KNOWN_ERRORS: &[&str] = &[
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
struct ServerStatus(String);
impl std::fmt::Display for ServerStatus {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&super::i18n::format_in(
            super::i18n::Language::English,
            SERVER_RETURNED,
            &[("status", self.0.clone())],
        ))
    }
}
impl std::error::Error for ServerStatus {}

/// Map a failure to its semantic message; unknown (library) errors stay raw.
pub fn describe(error: &anyhow::Error) -> super::i18n::Message {
    use super::i18n::Message;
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

/// Every source string this module can produce, for catalogue tests.
#[cfg(test)]
pub fn catalogue_sources() -> Vec<&'static str> {
    let mut all = KNOWN_ERRORS.to_vec();
    all.push(SERVER_RETURNED);
    all.push(PROCESSING_FAILED);
    all
}

#[derive(Debug)]
pub struct ImageFrame {
    pub rgba: Vec<u8>,
    pub delay_ms: u32,
}

#[derive(Debug)]
pub struct DecodedImage {
    pub width: u32,
    pub height: u32,
    pub frames: Vec<ImageFrame>,
}

fn dimensions(width: u32, height: u32) -> Result<()> {
    ensure!(
        width > 0
            && height > 0
            && width <= MAX_SIDE
            && height <= MAX_SIDE
            && u64::from(width) * u64::from(height) <= MAX_PIXELS,
        IMAGE_DIMENSIONS
    );
    Ok(())
}

fn limits() -> image::Limits {
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(MAX_SIDE);
    limits.max_image_height = Some(MAX_SIDE);
    limits.max_alloc = Some(64 * 1024 * 1024);
    limits
}

/// Decode supported raster formats, preserving composited GIF frames and timing.
pub fn decode(bytes: &[u8]) -> Result<DecodedImage> {
    ensure!(
        !bytes.is_empty() && bytes.len() <= MAX_REMOTE_ENCODED_BYTES,
        IMAGE_TOO_LARGE_ENCODED
    );
    let format = image::guess_format(bytes).context(UNSUPPORTED_IMAGE)?;
    ensure!(
        matches!(
            format,
            ImageFormat::Png | ImageFormat::Jpeg | ImageFormat::WebP | ImageFormat::Gif
        ),
        USE_SUPPORTED_FORMAT
    );
    let (mut width, mut height) = image::ImageReader::with_format(Cursor::new(bytes), format)
        .into_dimensions()
        .context(INVALID_IMAGE_HEADER)?;
    dimensions(width, height)?;
    let mut frames = Vec::new();
    if format == ImageFormat::Gif {
        let mut decoder = image::codecs::gif::GifDecoder::new(Cursor::new(bytes))?;
        decoder.set_limits(limits())?;
        let source_pixels = u64::from(width) * u64::from(height);
        let longest = width.max(height);
        if longest > GIF_PREVIEW_SIDE {
            width = (width * GIF_PREVIEW_SIDE / longest).max(1);
            height = (height * GIF_PREVIEW_SIDE / longest).max(1);
        }
        let frame_bytes = width as usize * height as usize * 4;
        for frame in decoder.into_frames() {
            ensure!(
                frames.len() < MAX_FRAMES
                    && (frames.len() + 1) * frame_bytes <= MAX_RGBA_BYTES
                    && (frames.len() as u64 + 1) * source_pixels <= MAX_SOURCE_PIXELS,
                GIF_LIMIT
            );
            let frame = frame.context(INVALID_GIF_FRAME)?;
            let (numerator, denominator) = frame.delay().numer_denom_ms();
            let delay_ms = (numerator / denominator.max(1)).clamp(20, 10_000);
            let original = frame.into_buffer();
            let buffer = if original.dimensions() == (width, height) {
                original
            } else {
                image::imageops::resize(
                    &original,
                    width,
                    height,
                    image::imageops::FilterType::Triangle,
                )
            };
            frames.push(ImageFrame {
                rgba: buffer.into_raw(),
                delay_ms,
            });
        }
        ensure!(!frames.is_empty(), GIF_NO_FRAMES);
    } else {
        let mut reader = image::ImageReader::with_format(Cursor::new(bytes), format);
        reader.limits(limits());
        let image = reader.decode().context(INVALID_IMAGE_DATA)?.into_rgba8();
        frames.push(ImageFrame {
            rgba: image.into_raw(),
            delay_ms: 100,
        });
    }
    Ok(DecodedImage {
        width,
        height,
        frames,
    })
}

/// Extract one direct HTTPS raster-image URL from ordinary message text.
pub fn image_url(body: &str) -> Option<String> {
    body.split_whitespace().find_map(|token| {
        let token = token.trim_matches(|c: char| {
            matches!(
                c,
                '<' | '>' | '"' | '\'' | '(' | ')' | '[' | ']' | ',' | ';'
            )
        });
        let url = reqwest::Url::parse(token).ok()?;
        validate_url(&url).ok()?;
        let path = url.path().to_ascii_lowercase();
        [".png", ".jpg", ".jpeg", ".webp", ".gif"]
            .iter()
            .any(|ext| path.ends_with(ext))
            .then(|| url.to_string())
    })
}

fn validate_url(url: &reqwest::Url) -> Result<()> {
    ensure!(
        url.scheme() == "https"
            && url.host_str().is_some()
            && url.port_or_known_default() == Some(443)
            && url.username().is_empty()
            && url.password().is_none(),
        ONLY_PUBLIC_HTTPS
    );
    if let Ok(address) = url
        .host_str()
        .unwrap_or_default()
        .trim_matches(['[', ']'])
        .parse::<IpAddr>()
    {
        ensure!(public_ip(address), PRIVATE_ADDRESS_BLOCKED);
    }
    Ok(())
}

fn public_ip(address: IpAddr) -> bool {
    match address {
        IpAddr::V4(ip) => {
            let [a, b, c, _] = ip.octets();
            !(a == 0
                || a == 10
                || a == 127
                || a >= 224
                || (a == 100 && (64..=127).contains(&b))
                || (a == 169 && b == 254)
                || (a == 172 && (16..=31).contains(&b))
                || (a == 192 && (b == 168 || b == 0 || (b == 88 && c == 99)))
                || (a == 198 && (b == 18 || b == 19 || (b == 51 && c == 100)))
                || (a == 203 && b == 0 && c == 113))
        }
        IpAddr::V6(ip) => {
            let s = ip.segments();
            // Only native global-unicast addresses; exclude special-purpose,
            // documentation, NAT64 and transition networks conservatively.
            (s[0] & 0xe000) == 0x2000
                && !(s[0] == 0x2001 && (s[1] < 0x0200 || s[1] == 0x0db8))
                && s[0] != 0x2002
                && !(s[0] == 0x3fff && s[1] < 0x1000)
        }
    }
}

/// Download without ambient proxies, cookies or credentials. Every redirect is
/// revalidated and resolved once, then the verified addresses are pinned for TLS.
pub async fn fetch(url: &str) -> Result<Vec<u8>> {
    tokio::time::timeout(Duration::from_secs(30), fetch_inner(url))
        .await
        .context(DOWNLOAD_TIMED_OUT)?
}

async fn fetch_inner(url: &str) -> Result<Vec<u8>> {
    let mut url = reqwest::Url::parse(url).context(INVALID_IMAGE_URL)?;
    for redirect in 0..=3 {
        validate_url(&url)?;
        let host = url
            .host_str()
            .context(URL_NO_HOSTNAME)?
            .trim_matches(['[', ']']);
        let addresses: Vec<_> =
            tokio::time::timeout(Duration::from_secs(5), tokio::net::lookup_host((host, 443)))
                .await
                .context(DNS_TIMED_OUT)??
                .collect();
        ensure!(
            !addresses.is_empty()
                && addresses.len() <= 32
                && addresses.iter().all(|a| public_ip(a.ip())),
            PRIVATE_ADDRESS_BLOCKED
        );
        let _ = rustls::crypto::ring::default_provider().install_default();
        let client = reqwest::Client::builder()
            .no_proxy()
            .redirect(reqwest::redirect::Policy::none())
            .connect_timeout(Duration::from_secs(5))
            .timeout(Duration::from_secs(15))
            .resolve_to_addrs(host, &addresses)
            .build()?;
        let mut response = client
            .get(url.clone())
            .header(
                reqwest::header::ACCEPT,
                "image/png,image/jpeg,image/webp,image/gif",
            )
            .send()
            .await?;
        if response.status().is_redirection() {
            ensure!(redirect < 3, TOO_MANY_REDIRECTS);
            let location = response
                .headers()
                .get(reqwest::header::LOCATION)
                .context(REDIRECT_NO_LOCATION)?
                .to_str()?;
            url = url.join(location).context(INVALID_REDIRECT)?;
            continue;
        }
        ensure!(
            response.status().is_success(),
            ServerStatus(response.status().to_string())
        );
        ensure!(
            response
                .content_length()
                .is_none_or(|length| length <= MAX_REMOTE_ENCODED_BYTES as u64),
            IMAGE_EXCEEDS_LIMIT
        );
        let mut bytes = Vec::new();
        while let Some(chunk) = response.chunk().await? {
            ensure!(
                bytes.len().saturating_add(chunk.len()) <= MAX_REMOTE_ENCODED_BYTES,
                IMAGE_EXCEEDS_LIMIT
            );
            bytes.extend_from_slice(&chunk);
        }
        ensure!(!bytes.is_empty(), RESPONSE_EMPTY);
        return Ok(bytes);
    }
    bail!(TOO_MANY_REDIRECTS)
}

/// Read an explicitly requested native clipboard image. This can block on the
/// clipboard owner; prefer a worker even when PNG encoding is split off.
pub fn clipboard_image() -> Result<arboard::ImageData<'static>> {
    let mut clipboard = arboard::Clipboard::new().context(CANNOT_OPEN_CLIPBOARD)?;
    let image = clipboard.get_image().context(CLIPBOARD_NO_IMAGE)?;
    // Validation belongs to the preview worker so image errors are shown instead of
    // falling through to ordinary text paste.
    Ok(image)
}

/// Encode a native clipboard image on a blocking worker for a preview draft.
pub fn encode_clipboard_png(image: arboard::ImageData<'_>) -> Result<Vec<u8>> {
    let width = u32::try_from(image.width)?;
    let height = u32::try_from(image.height)?;
    dimensions(width, height)?;
    ensure!(
        image.bytes.len() == width as usize * height as usize * 4,
        INVALID_CLIPBOARD_DATA
    );
    let mut bytes = Vec::new();
    image::codecs::png::PngEncoder::new(&mut bytes).write_image(
        &image.bytes,
        width,
        height,
        image::ExtendedColorType::Rgba8,
    )?;
    ensure!(bytes.len() <= MAX_ENCODED_BYTES, CLIPBOARD_TOO_LARGE);
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_https_images_without_treating_paths_as_urls() {
        assert_eq!(
            image_url("look https://example.org/cat.GIF?x=1"),
            Some("https://example.org/cat.GIF?x=1".into())
        );
        for body in [
            "file:///tmp/cat.png",
            "/tmp/cat.png",
            "http://example.org/a.png",
            "https://example.org/page",
            "https://user:secret@example.org/a.png",
            "https://127.0.0.1/a.png",
        ] {
            assert!(image_url(body).is_none(), "{body}");
        }
    }

    #[test]
    fn blocks_private_reserved_and_transition_addresses() {
        for address in [
            "0.0.0.0",
            "10.0.0.1",
            "100.64.0.1",
            "127.0.0.1",
            "169.254.169.254",
            "172.16.1.1",
            "192.168.0.1",
            "192.0.2.1",
            "198.18.0.1",
            "198.51.100.1",
            "203.0.113.1",
            "224.0.0.1",
            "240.0.0.1",
            "::1",
            "::ffff:8.8.8.8",
            "fc00::1",
            "fe80::1",
            "2001:db8::1",
            "2002:7f00:1::",
            "3fff::1",
        ] {
            assert!(!public_ip(address.parse().unwrap()), "{address}");
        }
        for address in [
            "8.8.8.8",
            "1.1.1.1",
            "2606:4700:4700::1111",
            "2001:4860:4860::8888",
        ] {
            assert!(public_ip(address.parse().unwrap()), "{address}");
        }
    }

    #[test]
    fn validates_url_scheme_port_and_credentials() {
        for url in [
            "http://example.org/a.png",
            "https://example.org:8080/a.png",
            "https://a:b@example.org/a.png",
            "https://[::1]/a.gif",
        ] {
            assert!(validate_url(&reqwest::Url::parse(url).unwrap()).is_err());
        }
    }

    #[test]
    fn decodes_png_and_preserves_rgba() {
        let mut png = Vec::new();
        image::codecs::png::PngEncoder::new(&mut png)
            .write_image(&[1, 2, 3, 255], 1, 1, image::ExtendedColorType::Rgba8)
            .unwrap();
        let decoded = decode(&png).unwrap();
        assert_eq!((decoded.width, decoded.height), (1, 1));
        assert_eq!(decoded.frames[0].rgba, [1, 2, 3, 255]);
    }

    #[test]
    fn rejects_oversized_encoded_data_and_dimensions() {
        assert!(decode(&vec![0; MAX_REMOTE_ENCODED_BYTES + 1]).is_err());
        assert!(dimensions(4097, 1).is_err());
        assert!(dimensions(4096, 4096).is_err());
        assert!(dimensions(0, 1).is_err());
    }

    fn gif(frame_count: usize) -> Vec<u8> {
        let mut bytes = Vec::new();
        {
            let mut encoder = image::codecs::gif::GifEncoder::new(&mut bytes);
            for i in 0..frame_count {
                let buffer = image::RgbaImage::from_pixel(2, 2, image::Rgba([i as u8, 0, 0, 255]));
                encoder
                    .encode_frame(image::Frame::from_parts(
                        buffer,
                        0,
                        0,
                        image::Delay::from_numer_denom_ms(50, 1),
                    ))
                    .unwrap();
            }
        }
        bytes
    }

    #[test]
    fn retains_animated_gif_frames_and_delay() {
        let decoded = decode(&gif(2)).unwrap();
        assert_eq!(decoded.frames.len(), 2);
        assert_eq!(decoded.frames[1].rgba[0], 1);
        assert_eq!(decoded.frames[0].delay_ms, 50);
    }

    #[test]
    fn bounds_gif_preview_dimensions_without_dropping_frames() {
        let mut bytes = Vec::new();
        {
            let mut encoder = image::codecs::gif::GifEncoder::new(&mut bytes);
            for _ in 0..2 {
                encoder
                    .encode_frame(image::Frame::new(image::RgbaImage::new(400, 100)))
                    .unwrap();
            }
        }
        let decoded = decode(&bytes).unwrap();
        assert_eq!((decoded.width, decoded.height), (384, 96));
        assert_eq!(decoded.frames.len(), 2);
        assert_eq!(decoded.frames[0].rgba.len(), 384 * 96 * 4);
    }

    #[test]
    fn clipboard_encoding_validates_raw_size() {
        let image = arboard::ImageData {
            width: 2,
            height: 2,
            bytes: std::borrow::Cow::Owned(vec![0; 3]),
        };
        assert!(encode_clipboard_png(image).is_err());
    }

    #[test]
    fn rejects_excessive_animation_frames() {
        assert!(decode(&gif(MAX_FRAMES + 1)).is_err());
    }
}
