#![allow(
    clippy::unwrap_used,
    reason = "The in-memory GIF fixture must encode and decode successfully before playback assertions are meaningful."
)]

use super::{
    ATTACHMENTS_IN_CHANNELS, CANNOT_PASTE, DECODING_IMAGE, DELIVERY_UNCONFIRMED, Entry,
    IMAGE_QUEUE_FULL, IMAGE_READY, IMAGE_TIMED_OUT, IMAGE_UNAVAILABLE, LOADING_IMAGE,
    PREPARING_IMAGE, PREVIEW_CACHE_FULL, SELECT_ORIGINAL_CHANNEL, SENDING_IMAGE,
    WAIT_FOR_OPERATION, chat_images,
};

use crate::ui::i18n::{Language, text_in};

#[test]
fn image_messages_resolve_to_russian() {
    let mut sources = chat_images::test_support::catalogue_sources();
    sources.extend([
        LOADING_IMAGE,
        DECODING_IMAGE,
        PREVIEW_CACHE_FULL,
        IMAGE_UNAVAILABLE,
        IMAGE_TIMED_OUT,
        IMAGE_QUEUE_FULL,
        CANNOT_PASTE,
        WAIT_FOR_OPERATION,
        ATTACHMENTS_IN_CHANNELS,
        PREPARING_IMAGE,
        SELECT_ORIGINAL_CHANNEL,
        SENDING_IMAGE,
        IMAGE_READY,
        DELIVERY_UNCONFIRMED,
    ]);
    for source in sources {
        assert_ne!(text_in(Language::Russian, source), source, "{source}");
    }
}

#[test]
fn loading_sentinel_survives_translation() {
    let entry = Entry::new(LOADING_IMAGE);
    assert!(entry.loading());
    assert!(!Entry::new(IMAGE_TIMED_OUT).loading());
}

#[test]
fn decoded_gif_playback_advances_real_frames_and_loops() {
    use std::time::{Duration, Instant};
    let mut bytes = Vec::new();
    {
        let mut encoder = image::codecs::gif::GifEncoder::new(&mut bytes);
        for color in [[255, 0, 0, 255], [0, 0, 255, 255]] {
            encoder
                .encode_frame(image::Frame::from_parts(
                    image::RgbaImage::from_pixel(2, 2, image::Rgba(color)),
                    0,
                    0,
                    image::Delay::from_numer_denom_ms(1_000, 1),
                ))
                .unwrap();
        }
    }
    let decoded = chat_images::decode(&bytes).unwrap();
    assert_ne!(decoded.frames[0].rgba, decoded.frames[1].rgba);
    let mut animation = super::Animation::new(decoded);
    assert_eq!(animation.frame(), animation.frames[0].0);
    animation.started = Instant::now() - Duration::from_millis(1_100);
    assert_eq!(animation.frame(), animation.frames[1].0);
    animation.started = Instant::now() - Duration::from_millis(2_100);
    assert_eq!(animation.frame(), animation.frames[0].0);
}
