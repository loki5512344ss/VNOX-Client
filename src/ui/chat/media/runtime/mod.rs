use crate::ui::{chat::media::images as chat_images, i18n::Message};
use std::cell::RefCell;
mod bindings;
mod model;
mod tick;
pub use bindings::wire;
pub use model::refresh_language;
use model::{DECODING_IMAGE, Entry, Media, Ready};
pub use tick::tick;
thread_local! { static MEDIA: RefCell<Media> = RefCell::new(Media::default()); }
pub fn receive(result: vnox_client::proto::wire::AttachmentResult) {
    MEDIA.with(|m| {
        let mut m = m.borrow_mut();
        if let Some(p) = m.pending.as_mut()
            && p.request.as_deref() == Some(&result.request_id)
        {
            if result.error.is_empty() {
                m.pending = None;
            } else {
                p.request = None;
            }
            // Display delivery state on the next UI tick.
            let _ = m.tx.send(Ready {
                key: "upload-status".into(),
                // Server-provided text is shown as received.
                result: Err(Message::Server(result.error)),
                clipboard: None,
            });
            return;
        }
        let key = result.request_id;
        let expected = format!(
            "attachment:{}:{}:{}",
            m.generation, result.channel_id, result.attachment_id
        );
        if key != expected || !m.cache.get(&key).is_some_and(Entry::loading) {
            return;
        }

        if !result.error.is_empty() {
            if let Some(e) = m.cache.get_mut(&key) {
                e.error = Message::Server(result.error);
            }
            return;
        }
        if let Some(entry) = m.cache.get_mut(&key) {
            entry.error = Message::from(DECODING_IMAGE);
        }
        let tx = m.tx.clone();
        m.workers += 1;
        tokio::task::spawn_blocking(move || {
            let decoded = chat_images::decode(&result.data).map_err(|e| chat_images::describe(&e));
            let _ = tx.send(Ready {
                key,
                result: decoded,
                clipboard: None,
            });
        });
    });
}

#[cfg(test)]
#[path = "../../../../../tests/unit/ui__chat_media__server_text_tests.rs"]
mod server_text_tests;
