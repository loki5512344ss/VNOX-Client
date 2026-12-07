//! Voice connection status: one state machine feeds the status bar, the sidebar and the
//! voice page, so they can never disagree.
use crate::ui::state::{ConnState, UiState, VoiceUiState};

/// What the interface shows about the voice connection.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VoiceStatus {
    Off,
    /// A join was requested and audio is not running yet.
    Joining,
    /// Audio is running in the voice room.
    Connected,
    Failed(String),
}

impl UiState {
    /// Derives the displayed voice status from the connection and voice state. A running
    /// session is always shown as connected, also while a switch to another room is pending,
    /// because its microphone is still live.
    pub fn voice_status(&self) -> VoiceStatus {
        if !matches!(self.conn, ConnState::Connected { .. }) {
            return VoiceStatus::Off;
        }
        match &self.voice {
            VoiceUiState::Active { .. } => VoiceStatus::Connected,
            _ if self.pending_voice_join.is_some() => VoiceStatus::Joining,
            VoiceUiState::Off => VoiceStatus::Off,
            VoiceUiState::Error(message) => VoiceStatus::Failed(message.clone()),
        }
    }

    /// Handles a click on a voice channel. Returns true when a join request must be sent to
    /// the server. Clicking the room you are already in (or already joining) only shows it:
    /// the server does not answer a repeated join, so waiting for a reply would leave
    /// "joining" on screen forever.
    pub fn request_voice_join(&mut self, channel_id: &str) -> bool {
        self.showing_voice = true;
        let in_room =
            matches!(&self.voice, VoiceUiState::Active { channel } if channel == channel_id);
        if in_room || self.pending_voice_join.as_deref() == Some(channel_id) {
            return false;
        }
        self.pending_voice_join = Some(channel_id.to_string());
        true
    }

    /// Leaving also cancels a join waiting on an asynchronous profile refresh.
    pub fn take_voice_leave_targets(&mut self) -> Vec<String> {
        let mut targets = Vec::new();
        for id in [self.voice_target.take(), self.pending_voice_join.take()]
            .into_iter()
            .flatten()
        {
            if !targets.contains(&id) {
                if let Some(channel) = self.channels.iter_mut().find(|channel| channel.id == id) {
                    channel.members.clear();
                }
                targets.push(id);
            }
        }
        targets
    }

    /// Revoked subscriptions no longer receive membership updates.
    pub fn revoke_voice_room(&mut self, channel_id: &str) {
        if let Some(channel) = self
            .channels
            .iter_mut()
            .find(|channel| channel.id == channel_id)
        {
            channel.members.clear();
        }
        if self.pending_voice_join.as_deref() == Some(channel_id) {
            self.pending_voice_join = None;
        }
        if self.voice_target.as_deref() == Some(channel_id) {
            self.voice_target = None;
        }
    }

    /// The server refused or lost a pending join: stop showing "joining". The current session
    /// is left untouched.
    pub fn cancel_pending_voice_join(&mut self) {
        self.pending_voice_join = None;
    }
}

#[cfg(test)]
#[path = "../../../../tests/unit/ui__state__voice__tests.rs"]
mod tests;
