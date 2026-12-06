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

    pub(super) fn watch(&self) {
        self.stop_viewing();
        let index = usize::try_from(self.window.get_broadcast_index()).ok();
        let share = index.and_then(|index| self.shares.borrow().get(index).cloned());
        if let Some(share) = share {
            if let Err(error) = self.manager.borrow_mut().watch(&share.id) {
                self.set_error(&error);
                return;
            }
            crate::ui::voice::share::sync_viewer_palette(&self.window, &self.viewer);
            self.viewer
                .set_publisher(self.publisher_name(&share.publisher_user).into());
            self.viewer.set_has_frame(false);
            self.viewer.set_frame(slint::Image::default());
            self.viewer.set_audio_enabled(true);
            *self.viewing.borrow_mut() = Some(share.id);
            let _ = self.viewer.show();
        }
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
