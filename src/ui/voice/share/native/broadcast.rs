use slint::ComponentHandle;

use vnox_client::media::peer::Tracks;

use super::Controller;
impl Controller {
    pub(super) fn toggle_broadcast(&self) {
        let mut manager = self.manager.borrow_mut();
        if manager.publication_pending() {
            manager.stop_publishing();
            self.window.set_publishing(false);
            self.window.set_publication_starting(false);
            return;
        }
        let session = self.session.borrow();
        let Some(session) = session.as_ref() else {
            return;
        };
        let tracks = Tracks {
            application_audio: self.window.get_audio_mode() > 0,
            microphone: false,
        };
        if let Err(error) = manager.publish(&session.feed, tracks) {
            self.set_error(&error);
        }
    }

    pub(super) fn watch(&self, id: &str) {
        let Some(main) = self.main.upgrade() else {
            return;
        };
        let Some(state) = self.state.upgrade() else {
            return;
        };
        let Ok(state) = state.try_borrow() else {
            return;
        };
        let session = match &state.ui.conn {
            crate::ui::state::ConnState::Connected { session_id, .. } => session_id.as_str(),
            _ => "",
        };
        let channel = if session.is_empty() {
            None
        } else {
            state.voice_channel.as_deref()
        };
        self.manager.borrow_mut().set_scope(session, channel);
        let share = self
            .manager
            .borrow()
            .shares()
            .into_iter()
            .find(|share| share.id == id && share.publisher_session != session);
        let Some(share) = share else {
            main.global::<crate::ui::slint::VoiceState>()
                .set_broadcast_error(
                    crate::ui::i18n::text("Screen share is no longer available").into(),
                );
            return;
        };
        drop(state);
        crate::ui::voice::share::sync_palette(&main, &self.window);
        crate::ui::voice::share::sync_viewer_palette(&self.window, &self.viewer);
        let already_watching =
            self.viewing.borrow().as_deref() == Some(id) && self.manager.borrow().is_watching(id);
        if !already_watching {
            if self.viewing.borrow().as_deref() == Some(id) {
                self.stop_viewing();
            }
            let result = self.manager.borrow_mut().watch(id);
            if let Err(error) = result {
                self.watch_error(&main, &error);
                return;
            }
            self.stop_viewing();
            self.viewer
                .set_publisher(self.publisher_name(&share.publisher_user).into());
            self.viewer.set_has_frame(false);
            self.viewer.set_frame(slint::Image::default());
            self.viewer.set_audio_enabled(true);
            *self.viewing.borrow_mut() = Some(share.id);
        }
        main.global::<crate::ui::slint::VoiceState>()
            .set_broadcast_error("".into());
        if let Err(error) = self.viewer.show() {
            self.stop_viewing();
            self.watch_error(&main, &error.to_string());
        }
    }

    pub(super) fn watch_error(&self, main: &crate::ui::slint::MainWindow, error: &str) {
        tracing::warn!(%error, "Cannot open broadcast viewer");
        main.global::<crate::ui::slint::VoiceState>()
            .set_broadcast_error(
                crate::ui::i18n::text("Could not open the screen share. Try again.").into(),
            );
    }

    pub(super) fn publisher_name(&self, user: &str) -> String {
        self.state
            .upgrade()
            .and_then(|state| {
                state
                    .try_borrow()
                    .ok()
                    .map(|state| state.ui.nick_for(user).to_owned())
            })
            .unwrap_or_else(|| user.into())
    }

    pub(super) fn clear_mixer(&self) {
        if let Some(state) = self.state.upgrade()
            && let Ok(state) = state.try_borrow()
            && let Some(audio) = &state.audio
        {
            audio.media_mixer().clear();
        }
    }

    pub(super) fn stop_viewing(&self) {
        if let Some(id) = self.viewing.borrow_mut().take() {
            self.manager.borrow_mut().unwatch(&id);
        }
        self.clear_mixer();
        self.viewer.set_frame(slint::Image::default());
        self.viewer.set_has_frame(false);
        let _ = self.viewer.hide();
    }
}
