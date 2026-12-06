use std::rc::Rc;
use vnox_client::media;
use vnox_client::media::AudioChoice;
use vnox_client::media::AudioKind;

use vnox_client::media::CaptureOptions;
use vnox_client::media::CaptureSession;

use super::{Controller, Event};
impl Controller {
    pub(in crate::ui::voice::share) fn refresh(&self) {
        let tx = self.tx.clone();
        tokio::spawn(async move {
            let _ = tx.send(Event::Sources(media::audio_sources().await));
        });
    }

    pub(super) fn set_error(&self, error: &str) {
        *self.error.borrow_mut() = Some(crate::ui::voice::share::messages::media_message(error));
    }

    pub(super) fn clear_error(&self) {
        self.error.borrow_mut().take();
        self.window.set_error("".into());
    }

    pub(super) fn filter_sources(&self) {
        let kind = match self.window.get_audio_mode() {
            1 => Some(AudioKind::Application),
            2 => Some(AudioKind::System),
            _ => None,
        };
        let selected: Vec<_> = self
            .sources
            .borrow()
            .iter()
            .filter(|source| Some(source.kind) == kind)
            .cloned()
            .collect();
        let labels: Vec<slint::SharedString> = selected
            .iter()
            .map(|source| source.name.as_str().into())
            .collect();
        self.window
            .set_audio_sources(Rc::new(slint::VecModel::from(labels)).into());
        self.window.set_source_index(0);
        *self.selected.borrow_mut() = selected;
    }

    pub(super) fn start(&self) {
        self.stop();
        self.clear_error();
        let audio = match self.window.get_audio_mode() {
            1 | 2 => {
                let index = usize::try_from(self.window.get_source_index()).ok();
                let selected = self.selected.borrow();
                let Some(source) = index.and_then(|index| selected.get(index)) else {
                    self.set_error("Select an available audio source first.");
                    return;
                };
                match source.kind {
                    AudioKind::Application => AudioChoice::Application(source.serial),
                    AudioKind::System => AudioChoice::System(source.serial),
                }
            }
            _ => AudioChoice::Disabled,
        };
        self.window.set_busy(true);
        let tx = self.tx.clone();
        let generation = self.generation.get();
        *self.pending.borrow_mut() = Some(tokio::spawn(async move {
            let _ = tx.send(Event::Capture(
                generation,
                CaptureSession::choose(CaptureOptions {
                    audio,
                    ..Default::default()
                })
                .await,
            ));
        }));
    }

    pub(super) fn stop(&self) {
        self.manager.borrow_mut().stop_publishing();
        self.generation.set(self.generation.get().wrapping_add(1));
        if let Some(task) = self.pending.borrow_mut().take() {
            task.abort();
        }
        self.session.borrow_mut().take();
        while self.rx.borrow_mut().try_recv().is_ok() {}
        *self.started.borrow_mut() = None;
        self.window.set_running(false);
        self.window.set_busy(false);
        self.window.set_publishing(false);
        self.window.set_publication_starting(false);
        self.window.set_has_frame(false);
        self.window.set_preview(slint::Image::default());
        self.window.set_audio_level(0.0);
    }
}
