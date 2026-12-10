use crate::ui::state::ConnState;
use slint::{ComponentHandle, Model};
use std::{
    rc::Rc,
    time::{Duration, Instant},
};
use vnox_client::media;

use vnox_client::media::peer::AudioTrack;

use vnox_client::proto::types::NetCommand;

use super::{Controller, Event};
impl Controller {
    pub(super) fn tick(&self) {
        loop {
            let event = self.rx.borrow_mut().try_recv();
            let Ok(event) = event else {
                break;
            };
            match event {
                Event::Sources(Ok(sources)) => {
                    *self.sources.borrow_mut() = sources;
                    self.filter_sources();
                }
                Event::Sources(Err(error)) => self.set_error(&error),
                Event::Capture(generation, result) => {
                    if generation != self.generation.get() {
                        continue;
                    }
                    self.pending.borrow_mut().take();
                    self.window.set_busy(false);
                    match result {
                        Ok(session) => {
                            *self.session.borrow_mut() = Some(session);
                            *self.started.borrow_mut() = Some(Instant::now());
                            self.window.set_running(true);
                        }
                        Err(error) => self.set_error(&error),
                    }
                }
            }
        }
        let mut failure = None;
        if let Some(session) = self.session.borrow().as_ref() {
            if let Err(error) = session.check() {
                failure = Some(error);
            }
            if let Some(frame) = session.feed.take_frame() {
                self.window.set_preview(image(&frame));
                self.window.set_has_frame(true);
                self.started.borrow_mut().take();
            }
            self.window.set_audio_level(session.feed.audio_level());
            if self
                .started
                .borrow()
                .is_some_and(|time| time.elapsed() > Duration::from_secs(10))
            {
                failure =
                    Some("No frames received. Capture stopped; select the source again.".into());
            }
        }
        if let Some(error) = failure {
            self.stop();
            self.set_error(&error);
        }
        if let Some(state) = self.state.upgrade()
            && let Ok(state) = state.try_borrow()
        {
            let session = match &state.ui.conn {
                ConnState::Connected { session_id, .. } => session_id.as_str(),
                _ => "",
            };
            let mut manager = self.manager.borrow_mut();
            let channel = if session.is_empty() {
                None
            } else {
                state.voice_channel.as_deref()
            };
            manager.set_scope(session, channel);
            self.window.set_can_broadcast(channel.is_some());
            // Existing voice owns microphone authorization. No duplicate mic track
            // is requested by this UI; the tap remains disabled by default.
            if let Some(audio) = &state.audio {
                audio.enable_media_microphone(false);
            }
            manager.tick();
            self.window.set_publishing(manager.publishing());
            self.window
                .set_publication_starting(manager.publication_pending() && !manager.publishing());
            self.window.set_viewers(manager.viewer_count() as i32);
            let shares: Vec<_> = manager
                .shares()
                .into_iter()
                .filter(|share| share.publisher_session != session)
                .collect();
            let rows: Vec<crate::ui::slint::BroadcastItem> = shares
                .iter()
                .map(|share| crate::ui::slint::BroadcastItem {
                    id: share.id.as_str().into(),
                    user_id: share.publisher_user.as_str().into(),
                    name: state.ui.nick_for(&share.publisher_user).into(),
                })
                .collect();
            if let Some(main) = self.main.upgrade() {
                let voice = main.global::<crate::ui::slint::VoiceState>();
                voice.set_sharing_screen(manager.publishing());
                let current = voice.get_broadcasts();
                if current.row_count() != rows.len()
                    || !current
                        .iter()
                        .zip(&rows)
                        .all(|(a, b)| a.id == b.id && a.user_id == b.user_id && a.name == b.name)
                {
                    voice.set_broadcasts(Rc::new(slint::VecModel::from(rows)).into());
                }
                if channel.is_none() {
                    voice.set_broadcast_error("".into());
                }
            }
            let mut commands = Vec::new();
            while let Some(control) = manager.take_control() {
                commands.push(NetCommand::MediaControl(control));
            }
            let net = state.net.clone();
            if !commands.is_empty() {
                tokio::spawn(async move {
                    for command in commands {
                        net.send(command).await;
                    }
                });
            }
            while let Some(error) = manager.take_error() {
                self.set_error(&error);
                if self.viewing.borrow().is_some()
                    && let Some(main) = self.main.upgrade()
                {
                    self.watch_error(&main, &error);
                }
            }
            let viewing = self.viewing.borrow().clone();
            if let Some(id) = viewing {
                if manager.is_watching(&id) {
                    if let Some(feed) = manager.remote_feed(&id) {
                        if let Some(frame) = feed.take_video() {
                            self.viewer.set_frame(image(&frame));
                            self.viewer.set_has_frame(true);
                        }
                        for (track, suffix) in [
                            (AudioTrack::Application, "app"),
                            (AudioTrack::Microphone, "mic"),
                        ] {
                            while let Some(frame) = feed.take_audio(track) {
                                if self.viewer.get_audio_enabled()
                                    && !state.ui.deafen
                                    && let Some(audio) = &state.audio
                                    && let Err(error) =
                                        audio.media_mixer().push(&format!("{id}:{suffix}"), frame)
                                {
                                    self.set_error(&error);
                                }
                            }
                        }
                    }
                } else {
                    self.viewing.borrow_mut().take();
                    self.viewer.set_frame(slint::Image::default());
                    self.viewer.set_has_frame(false);
                    let _ = self.viewer.hide();
                    if let Some(audio) = &state.audio {
                        audio.media_mixer().clear();
                    }
                }
            }
        }
        if let Some(error) = self.error.borrow().as_ref() {
            self.window.set_error(error.to_string().into());
        }
    }
}

fn image(frame: &media::VideoFrame) -> slint::Image {
    slint::Image::from_rgba8(
        slint::SharedPixelBuffer::<slint::Rgba8Pixel>::clone_from_slice(
            &frame.rgba,
            frame.width,
            frame.height,
        ),
    )
}
