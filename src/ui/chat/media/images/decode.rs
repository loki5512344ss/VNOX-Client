use super::messages::{
    CANNOT_OPEN_CLIPBOARD, CLIPBOARD_NO_IMAGE, CLIPBOARD_TOO_LARGE, GIF_LIMIT, GIF_NO_FRAMES,
    IMAGE_DIMENSIONS, IMAGE_TOO_LARGE_ENCODED, INVALID_CLIPBOARD_DATA, INVALID_GIF_FRAME,
    INVALID_IMAGE_DATA, INVALID_IMAGE_HEADER, UNSUPPORTED_IMAGE, USE_SUPPORTED_FORMAT,
};
use super::{
    GIF_PREVIEW_SIDE, MAX_ENCODED_BYTES, MAX_FRAMES, MAX_PIXELS, MAX_REMOTE_ENCODED_BYTES,
    MAX_RGBA_BYTES, MAX_SIDE, MAX_SOURCE_PIXELS,
};
use anyhow::{Context, Result, ensure};
use image::{AnimationDecoder, ImageDecoder, ImageEncoder, ImageFormat};
use std::io::Cursor;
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

pub(super) fn dimensions(width: u32, height: u32) -> Result<()> {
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
