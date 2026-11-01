//! Voice connection status: one state machine feeds the status bar, the sidebar and the
//! voice page, so they can never disagree.
use super::{ConnState, UiState, VoiceUiState};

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
                targets.push(id);
            }
        }
        targets
    }

    /// The server refused or lost a pending join: stop showing "joining". The current session
    /// is left untouched.
    pub fn cancel_pending_voice_join(&mut self) {
        self.pending_voice_join = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn leaving_cancels_pending_room_and_current_room_without_duplicate_requests() {
        let mut ui = UiState {
            voice_target: Some("current".into()),
            pending_voice_join: Some("waiting-for-profile".into()),
            ..Default::default()
        };
        assert_eq!(
            ui.take_voice_leave_targets(),
            vec!["current", "waiting-for-profile"]
        );
        assert!(ui.voice_target.is_none());
        assert!(ui.pending_voice_join.is_none());
        ui.voice_target = Some("same".into());
        ui.pending_voice_join = Some("same".into());
        assert_eq!(ui.take_voice_leave_targets(), vec!["same"]);
        assert!(ui.take_voice_leave_targets().is_empty());
    }

    fn connected() -> UiState {
        UiState {
            conn: ConnState::Connected {
                session_id: "s".into(),
                node_name: "n".into(),
            },
            ..UiState::default()
        }
    }

    fn active(channel: &str) -> VoiceUiState {
        VoiceUiState::Active {
            channel: channel.into(),
        }
    }

    #[test]
    fn joining_becomes_connected_only_when_audio_is_active() {
        let mut ui = connected();
        assert_eq!(ui.voice_status(), VoiceStatus::Off);
        assert!(ui.request_voice_join("lounge"));
        assert_eq!(ui.voice_status(), VoiceStatus::Joining);
        // The acknowledgement clears the request; audio start makes it connected.
        ui.pending_voice_join = None;
        ui.voice = active("lounge");
        assert_eq!(ui.voice_status(), VoiceStatus::Connected);
    }

    #[test]
    fn clicking_the_current_or_pending_room_never_restarts_joining() {
        let mut ui = connected();
        ui.voice = active("lounge");
        ui.showing_voice = false;
        assert!(!ui.request_voice_join("lounge"));
        assert!(ui.showing_voice);
        assert_eq!(ui.voice_status(), VoiceStatus::Connected);
        assert!(ui.request_voice_join("other"));
        assert!(!ui.request_voice_join("other"));
    }

    #[test]
    fn switching_rooms_keeps_showing_the_live_session_until_acknowledged() {
        let mut ui = connected();
        ui.voice = active("a");
        ui.voice_target = Some("a".into());
        assert!(ui.request_voice_join("b"));
        // The microphone is still live in A, so the UI must say so.
        assert_eq!(ui.voice, active("a"));
        assert_eq!(ui.voice_status(), VoiceStatus::Connected);
        // A refused join leaves the session in A alone.
        ui.cancel_pending_voice_join();
        assert_eq!(ui.voice, active("a"));
        assert_eq!(ui.voice_status(), VoiceStatus::Connected);
    }

    #[test]
    fn retry_after_failure_shows_joining_and_cancel_returns_to_failure() {
        let mut ui = connected();
        ui.voice = VoiceUiState::Error("no mic".into());
        assert_eq!(ui.voice_status(), VoiceStatus::Failed("no mic".into()));
        assert!(ui.request_voice_join("lounge"));
        assert_eq!(ui.voice_status(), VoiceStatus::Joining);
        ui.cancel_pending_voice_join();
        assert_eq!(ui.voice_status(), VoiceStatus::Failed("no mic".into()));
    }

    #[test]
    fn status_is_off_while_the_control_connection_is_down() {
        let ui = UiState {
            voice: active("lounge"),
            ..UiState::default()
        };
        assert_eq!(ui.voice_status(), VoiceStatus::Off);
    }
}
