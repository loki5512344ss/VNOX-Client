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
