//! Maps application events to notification sounds and plays them.
use std::sync::OnceLock;

use vnox_client::audio::sounds::{self, SoundEvent, SoundPlayer};
use vnox_client::proto::types::NetEvent;

use crate::AppState;
use crate::ui::state::{ConnState, UiState, VoiceUiState};

fn player() -> &'static SoundPlayer {
    static PLAYER: OnceLock<SoundPlayer> = OnceLock::new();
    PLAYER.get_or_init(SoundPlayer::default)
}

/// Plays `event` if the sound settings and the deafen state allow it.
pub fn play(state: &AppState, event: SoundEvent) {
    if let Some(event) = sounds::select(event, &state.ui.sounds, state.ui.deafen) {
        player().play(
            event,
            state.ui.sounds.gain(),
            state.audio.as_ref(),
            &state.ui.output_device_id,
        );
    }
}

/// Plays the test sound from the settings page, ignoring the category switches but not the
/// master switch or volume.
pub fn preview(state: &AppState) {
    let mut settings = state.ui.sounds;
    settings.voice_room = true;
    if let Some(event) = sounds::select(SoundEvent::PeerJoined, &settings, false) {
        player().play(
            event,
            settings.gain(),
            state.audio.as_ref(),
            &state.ui.output_device_id,
        );
    }
}

/// True when the person is looking at the text channel `channel_id`.
fn viewing_channel(ui: &UiState, channel_id: &str) -> bool {
    !ui.showing_voice
        && !ui.browsing_dms
        && ui.active_dm_id.is_none()
        && ui.active_channel.as_deref() == Some(channel_id)
}

/// The sound a network event should make, before settings are applied.
pub fn sound_for_event(
    ui: &UiState,
    own_id: &str,
    own_nickname: &str,
    event: &NetEvent,
) -> Option<SoundEvent> {
    match event {
        NetEvent::Connected { .. } => Some(SoundEvent::Connected),
        // Only a connection that was established can be lost; failed attempts stay quiet.
        NetEvent::Disconnected { .. } if matches!(ui.conn, ConnState::Connected { .. }) => {
            Some(SoundEvent::ConnectionLost)
        }
        NetEvent::Error { .. } => Some(SoundEvent::Error),
        NetEvent::UserJoin {
            channel_id,
            user_id,
            ..
        } if user_id != own_id && in_current_voice_room(ui, channel_id) => {
            Some(SoundEvent::PeerJoined)
        }
        NetEvent::UserLeave {
            channel_id,
            user_id,
        } if user_id != own_id && in_current_voice_room(ui, channel_id) => {
            Some(SoundEvent::PeerLeft)
        }
        NetEvent::ChatMessage {
            channel_id,
            sender_id,
            content,
            ..
        } => sounds::message_event(
            sender_id == own_id,
            sounds::is_mention(content, own_nickname),
            viewing_channel(ui, channel_id),
        ),
        NetEvent::DmMessage {
            dm_id, sender_id, ..
        } => sounds::message_event(
            sender_id == own_id,
            false,
            !ui.showing_voice && ui.active_dm_id.as_deref() == Some(dm_id.as_str()),
        ),
        _ => None,
    }
}

fn in_current_voice_room(ui: &UiState, channel_id: &str) -> bool {
    matches!(&ui.voice, VoiceUiState::Active { channel } if channel == channel_id)
}

#[cfg(test)]
mod tests {
    include!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/unit/ui__sounds__tests.rs"
    ));
}
