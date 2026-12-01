use super::{Message};

use crate::ui::i18n::{Language, text_in};

/// Texts the gateway sends for forum and attachment failures (VNOX-Server handlers).
const SERVER_TEXTS: &[&str] = &[
    "image attachments require a text channel",
    "guild membership required",
    "MESSAGE_SEND permission required",
    "image request rate limit reached",
    "image not found",
    "forum not found",
    "forum requests are too frequent",
    "topic not found in this forum",
];

#[test]
fn known_server_texts_translate_and_unknown_ones_are_shown_as_received() {
    for source in SERVER_TEXTS {
        assert_ne!(text_in(Language::Russian, source), *source, "{source}");
    }
    assert_eq!(
        Message::Server("something new from a newer server".into()).to_string(),
        "something new from a newer server"
    );
}
