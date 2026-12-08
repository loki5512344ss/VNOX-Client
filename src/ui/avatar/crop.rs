use std::io::{Cursor, Read};
use std::path::Path;

use image::{DynamicImage, ImageDecoder, ImageFormat, ImageReader};

const MAX_FILE_BYTES: usize = 10 * 1024 * 1024;
const MAX_DIMENSION: u32 = 4096;
const OUTPUT_SIZE: u32 = 256;

#[derive(Debug)]
pub struct CropSource {
    image: DynamicImage,
    pub zoom: f32,
    pub offset_x: f32,
    pub offset_y: f32,
}

impl CropSource {
    pub fn load(path: &Path) -> Result<Self, String> {
        let file = std::fs::File::open(path).map_err(|e| {
            crate::ui::i18n::format("Could not open photo: {e}", &[("e", e.to_string())])
        })?;
        if file.metadata().map_err(|e| e.to_string())?.len() > MAX_FILE_BYTES as u64 {
            return Err(crate::ui::i18n::text("Photo is too large: maximum 10 MB."));
        }
        let mut bytes = Vec::new();
        file.take(MAX_FILE_BYTES as u64 + 1)
            .read_to_end(&mut bytes)
            .map_err(|e| e.to_string())?;
        Self::decode(&bytes)
    }

    fn decode(bytes: &[u8]) -> Result<Self, String> {
        if bytes.len() > MAX_FILE_BYTES {
            return Err(crate::ui::i18n::text("Photo is too large: maximum 10 MB."));
        }
        let format = image::guess_format(bytes).map_err(|_| {
            crate::ui::i18n::text("Could not recognise the image. Choose PNG, JPEG or WebP.")
        })?;
        if ![ImageFormat::Png, ImageFormat::Jpeg, ImageFormat::WebP].contains(&format) {
            return Err(crate::ui::i18n::text(
                "Only PNG, JPEG and WebP are supported. Animations and SVG are not supported.",
            ));
        }
        reject_animation(bytes, format)?;
        let mut limits = image::Limits::default();
        limits.max_image_width = Some(MAX_DIMENSION);
        limits.max_image_height = Some(MAX_DIMENSION);
        limits.max_alloc = Some(64 * 1024 * 1024);
        let mut reader = ImageReader::with_format(Cursor::new(bytes), format);
        reader.limits(limits);
        let mut decoder = reader.into_decoder().map_err(|e| {
            crate::ui::i18n::format("Could not read photo: {e}", &[("e", e.to_string())])
        })?;
        if decoder.dimensions().0 > MAX_DIMENSION || decoder.dimensions().1 > MAX_DIMENSION {
            return Err(crate::ui::i18n::text(
                "Image dimensions must not exceed 4096 pixels.",
            ));
        }
        let orientation = decoder.orientation().map_err(|e| {
            crate::ui::i18n::format(
                "Could not read photo orientation: {e}",
                &[("e", e.to_string())],
            )
        })?;
        let mut image = DynamicImage::from_decoder(decoder).map_err(|e| {
            crate::ui::i18n::format("Could not decode photo: {e}", &[("e", e.to_string())])
        })?;
        image.apply_orientation(orientation);
        if image.width() == 0 || image.height() == 0 {
            return Err(crate::ui::i18n::text("The image is empty."));
        }
        Ok(Self {
            image,
            zoom: 1.0,
            offset_x: 0.0,
            offset_y: 0.0,
        })
    }

    pub fn width(&self) -> u32 {
        self.image.width()
    }
    pub fn height(&self) -> u32 {
        self.image.height()
    }

    pub fn ui_image(&self) -> slint::Image {
        to_ui_image(&self.image)
    }

    pub fn adjust(&mut self, zoom: f32, x: f32, y: f32) {
        if !zoom.is_finite() || !x.is_finite() || !y.is_finite() {
            return;
        }
        self.zoom = zoom.clamp(1.0, 3.0);
        let side = self.width().min(self.height()) as f32 / self.zoom;
        let max_x = (self.width() as f32 / side - 1.0) / 2.0;
        let max_y = (self.height() as f32 / side - 1.0) / 2.0;
        self.offset_x = x.clamp(-max_x, max_x);
        self.offset_y = y.clamp(-max_y, max_y);
    }

    pub fn cropped_ui_image(&self) -> slint::Image {
        to_avatar_image(&self.cropped())
    }

    pub fn cropped(&self) -> DynamicImage {
        let side = (self.width().min(self.height()) as f32 / self.zoom)
            .round()
            .max(1.0) as u32;
        let left = ((self.width() - side) as f32 / 2.0 - self.offset_x * side as f32)
            .round()
            .clamp(0.0, (self.width() - side) as f32) as u32;
        let top = ((self.height() - side) as f32 / 2.0 - self.offset_y * side as f32)
            .round()
            .clamp(0.0, (self.height() - side) as f32) as u32;
        self.image.crop_imm(left, top, side, side).resize_exact(
            OUTPUT_SIZE,
            OUTPUT_SIZE,
            image::imageops::FilterType::Lanczos3,
        )
    }

    pub fn save_to(&self, path: &Path) -> Result<slint::Image, String> {
        let image = self.cropped();
        let mut encoded = Cursor::new(Vec::new());
        image
            .write_to(&mut encoded, ImageFormat::Png)
            .map_err(|e| {
                crate::ui::i18n::format("Could not prepare avatar: {e}", &[("e", e.to_string())])
            })?;
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let temporary = path.with_extension(format!("{}.tmp", uuid::Uuid::new_v4()));
        std::fs::write(&temporary, encoded.into_inner()).map_err(|e| {
            crate::ui::i18n::format("Could not save photo: {e}", &[("e", e.to_string())])
        })?;
        if let Err(error) = std::fs::rename(&temporary, path) {
            let _ = std::fs::remove_file(&temporary);
            return Err(crate::ui::i18n::format(
                "Could not apply avatar: {error}",
                &[("error", error.to_string())],
            ));
        }
        Ok(to_avatar_image(&image))
    }
}

fn reject_animation(bytes: &[u8], format: ImageFormat) -> Result<(), String> {
    let (mut offset, big_endian) = match format {
        ImageFormat::Png => (8usize, true),
        ImageFormat::WebP => (12usize, false),
        _ => return Ok(()),
    };
    while offset.checked_add(8).is_some_and(|end| end <= bytes.len()) {
        let (length, kind, padding) = if big_endian {
            let size = u32::from_be_bytes(
                bytes[offset..offset + 4]
                    .try_into()
                    .map_err(|_| crate::ui::i18n::text("Corrupt PNG."))?,
            ) as usize;
            (size, &bytes[offset + 4..offset + 8], 12usize)
        } else {
            let size = u32::from_le_bytes(
                bytes[offset + 4..offset + 8]
                    .try_into()
                    .map_err(|_| crate::ui::i18n::text("Corrupt WebP."))?,
            ) as usize;
            (size, &bytes[offset..offset + 4], 8usize + size % 2)
        };
        if kind == b"acTL" || kind == b"ANIM" || kind == b"ANMF" {
            return Err(crate::ui::i18n::text(
                "Animated images are not supported. Choose a still photo.",
            ));
        }
        offset = offset
            .checked_add(length)
            .and_then(|n| n.checked_add(padding))
            .ok_or(crate::ui::i18n::text("Corrupt image."))?;
        if offset > bytes.len() {
            break;
        } // The decoder reports truncated image details.
    }
    Ok(())
}

fn to_ui_image(image: &DynamicImage) -> slint::Image {
    let rgba = image.to_rgba8();
    let pixels = slint::SharedPixelBuffer::<slint::Rgba8Pixel>::clone_from_slice(
        rgba.as_raw(),
        rgba.width(),
        rgba.height(),
    );
    slint::Image::from_rgba8(pixels)
}

fn to_avatar_image(image: &DynamicImage) -> slint::Image {
    let rgba = image.to_rgba8();
    super::round::circular_image(slint::SharedPixelBuffer::clone_from_slice(
        rgba.as_raw(),
        rgba.width(),
        rgba.height(),
    ))
}

#[cfg(test)]
#[path = "../../../tests/unit/ui/avatar/crop/tests.rs"]
mod tests;
