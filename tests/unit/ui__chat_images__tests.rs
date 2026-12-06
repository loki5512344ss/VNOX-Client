use super::{
    MAX_FRAMES, MAX_REMOTE_ENCODED_BYTES, decode, dimensions, encode_clipboard_png, image_url,
    public_ip, validate_url,
};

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
use image::ImageEncoder;
