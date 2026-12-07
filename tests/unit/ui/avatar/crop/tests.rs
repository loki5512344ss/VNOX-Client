use super::{CropSource, Cursor, DynamicImage, ImageFormat, MAX_DIMENSION, MAX_FILE_BYTES};

use image::{GenericImageView, Rgba};

fn encoded(image: &DynamicImage) -> Vec<u8> {
    let mut bytes = Cursor::new(Vec::new());
    image.write_to(&mut bytes, ImageFormat::Png).unwrap();
    bytes.into_inner()
}

#[test]
fn bounded_crop_covers_square_and_pan_direction_matches_preview() {
    let pixels = image::RgbaImage::from_fn(400, 200, |x, _| {
        if x < 200 {
            Rgba([255, 0, 0, 255])
        } else {
            Rgba([0, 0, 255, 255])
        }
    });
    let mut source = CropSource::decode(&encoded(&DynamicImage::ImageRgba8(pixels))).unwrap();
    source.adjust(2.0, 999.0, 999.0);
    assert_eq!(source.offset_x, 1.5);
    assert_eq!(source.offset_y, 0.5);
    let cropped = source.cropped();
    assert_eq!(cropped.dimensions(), (256, 256));
    assert_eq!(cropped.get_pixel(128, 128), Rgba([255, 0, 0, 255]));
    source.adjust(2.0, -999.0, 0.0);
    assert_eq!(source.cropped().get_pixel(128, 128), Rgba([0, 0, 255, 255]));
    let before = source.zoom;
    source.adjust(f32::NAN, 0.0, 0.0);
    assert_eq!(source.zoom, before);
}

#[test]
fn rejects_oversized_dimensions_bad_images_and_unsupported_formats() {
    assert!(CropSource::decode(b"not an image").is_err());
    assert!(CropSource::decode(b"<svg xmlns='http://www.w3.org/2000/svg'/>").is_err());
    assert!(CropSource::decode(b"GIF89a").is_err());
    assert!(
        CropSource::decode(&vec![0; MAX_FILE_BYTES + 1])
            .unwrap_err()
            .contains("10")
    );
    let image = DynamicImage::new_rgba8(MAX_DIMENSION + 1, 1);
    assert!(CropSource::decode(&encoded(&image)).is_err());
}

#[test]
fn jpeg_exif_orientation_is_applied_before_crop() {
    let mut jpeg = Cursor::new(Vec::new());
    DynamicImage::new_rgb8(2, 3)
        .write_to(&mut jpeg, ImageFormat::Jpeg)
        .unwrap();
    let exif = b"Exif\0\0II\x2a\0\x08\0\0\0\x01\0\x12\x01\x03\0\x01\0\0\0\x06\0\0\0\0\0\0\0";
    let original = jpeg.into_inner();
    let mut oriented = original[..2].to_vec();
    oriented.extend_from_slice(&[0xff, 0xe1]);
    oriented.extend_from_slice(&((exif.len() + 2) as u16).to_be_bytes());
    oriented.extend_from_slice(exif);
    oriented.extend_from_slice(&original[2..]);
    let source = CropSource::decode(&oriented).unwrap();
    assert_eq!((source.width(), source.height()), (3, 2));
}

#[test]
fn failed_decode_and_cancel_do_not_replace_existing_avatar() {
    let path = std::env::temp_dir().join(format!("vnox-avatar-{}.png", uuid::Uuid::new_v4()));
    let initial = CropSource::decode(&encoded(&DynamicImage::new_rgba8(16, 16))).unwrap();
    initial.save_to(&path).unwrap();
    let old = std::fs::read(&path).unwrap();
    assert!(CropSource::decode(b"broken").is_err());
    let pending = CropSource::decode(&encoded(&DynamicImage::new_rgba8(32, 32))).unwrap();
    drop(pending); // Cancel discards pending image without a write.
    assert_eq!(std::fs::read(&path).unwrap(), old);
    assert_eq!(image::open(&path).unwrap().dimensions(), (256, 256));
    std::fs::remove_file(path).unwrap();
}
