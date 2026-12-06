use crate::ui::{
    chat::media::images as chat_images,
    i18n::{self, Message},
    slint::MainWindow,
};
use slint::{ComponentHandle, SharedPixelBuffer};
use std::{cell::RefCell, collections::HashMap, sync::mpsc, time::Instant};
pub(super) struct Animation {
    pub(super) frames: Vec<(slint::Image, u32)>,
    pub(super) ratio: f32,
    pub(super) started: Instant,
    pub(super) bytes: usize,
}
impl Animation {
    pub(super) fn new(image: chat_images::DecodedImage) -> Self {
        let bytes = image.frames.iter().map(|f| f.rgba.len()).sum();
        Self {
            frames: image
                .frames
                .into_iter()
                .map(|f| {
                    (
                        slint::Image::from_rgba8(SharedPixelBuffer::clone_from_slice(
                            &f.rgba,
                            image.width,
                            image.height,
                        )),
                        f.delay_ms.max(20),
                    )
                })
                .collect(),
            ratio: image.width as f32 / image.height as f32,
            started: Instant::now(),
            bytes,
        }
    }
    pub(super) fn frame(&self) -> slint::Image {
        let duration: u128 = self.frames.iter().map(|f| u128::from(f.1)).sum();
        let mut position = self.started.elapsed().as_millis() % duration.max(1);
        for (image, delay) in &self.frames {
            if position < u128::from(*delay) {
                return image.clone();
            }
            position -= u128::from(*delay);
        }
        self.frames[0].0.clone()
    }
}
/// English source of the in-flight sentinel; compared on the source, translated only for display.
pub(super) const LOADING_IMAGE: &str = "Loading image…";
pub(super) const DECODING_IMAGE: &str = "Decoding image…";
pub(super) const PREVIEW_CACHE_FULL: &str =
    "Preview cache is full. Open another channel to release images.";
pub(super) const IMAGE_UNAVAILABLE: &str = "Image unavailable: {error}";
pub(super) const IMAGE_TIMED_OUT: &str = "Image request timed out";
pub(super) const IMAGE_QUEUE_FULL: &str = "Image queue is full";
pub(super) const CANNOT_PASTE: &str = "Cannot paste image: {error}";
pub(super) const WAIT_FOR_OPERATION: &str = "Wait for the current image operation to finish.";
pub(super) const ATTACHMENTS_IN_CHANNELS: &str =
    "Image attachments are available in channels. You can send an HTTPS image link here.";
pub(super) const PREPARING_IMAGE: &str = "Preparing image…";
pub(super) const SELECT_ORIGINAL_CHANNEL: &str =
    "Select the original channel and connect before sending this image.";
pub(super) const SENDING_IMAGE: &str = "Sending image…";
pub(super) const IMAGE_READY: &str = "Image ready. Send it to this channel or cancel.";
pub(super) const DELIVERY_UNCONFIRMED: &str =
    "Image delivery could not be confirmed. Check the channel before retrying.";

pub(super) struct Entry {
    pub(super) image: Option<Animation>,
    /// Semantic status; `LOADING_IMAGE` is the in-flight sentinel.
    pub(super) error: Message,
    /// Failure reason shown inside `error` when it is parametrised.
    pub(super) cause: Option<Message>,
    pub(super) started: Instant,
}
impl Entry {
    pub(super) fn new(error: impl Into<Message>) -> Self {
        Self {
            image: None,
            error: error.into(),
            cause: None,
            started: Instant::now(),
        }
    }
    pub(super) fn loading(&self) -> bool {
        matches!(&self.error, Message::App(source, _) if *source == LOADING_IMAGE)
    }
    /// Render in the active language; the cause is translated separately, never re-parsed.
    pub(super) fn status(&self) -> String {
        match &self.cause {
            Some(cause) => i18n::format(IMAGE_UNAVAILABLE, &[("error", cause.to_string())]),
            None => self.error.to_string(),
        }
    }
}
pub(super) struct Ready {
    pub(super) key: String,
    pub(super) result: Result<chat_images::DecodedImage, Message>,
    pub(super) clipboard: Option<Vec<u8>>,
}
pub(super) struct Pending {
    pub(super) bytes: Vec<u8>,
    pub(super) image: Animation,
    pub(super) channel: String,
    pub(super) generation: u64,
    pub(super) request: Option<String>,
    pub(super) started: Instant,
}
pub(super) struct Media {
    pub(super) cache: HashMap<String, Entry>,
    pub(super) tx: mpsc::Sender<Ready>,
    pub(super) rx: mpsc::Receiver<Ready>,
    pub(super) pending: Option<Pending>,
    pub(super) clipboard_key: Option<String>,
    pub(super) generation: u64,
    pub(super) workers: usize,
}
impl Default for Media {
    fn default() -> Self {
        let (tx, rx) = mpsc::channel();
        Self {
            cache: HashMap::new(),
            tx,
            rx,
            pending: None,
            clipboard_key: None,
            generation: 0,
            workers: 0,
        }
    }
}
thread_local! { static STATUS: RefCell<Message> = const { RefCell::new(Message::Raw(String::new())) }; }

/// Shows an image status and remembers its semantic message so a language switch can re-render it.
pub(in crate::ui) fn show_status(window: &MainWindow, message: Message) {
    window
        .global::<crate::ui::slint::ChatState>()
        .set_image_status(message.to_string().into());
    STATUS.with(|status| *status.borrow_mut() = message);
}

/// Re-renders the current image status in the active language.
pub fn refresh_language(window: &MainWindow) {
    let text = STATUS.with(|status| status.borrow().to_string());
    window
        .global::<crate::ui::slint::ChatState>()
        .set_image_status(text.into());
}

#[cfg(test)]
#[path = "../../../../../tests/unit/ui__chat_media__tests.rs"]
mod tests;
