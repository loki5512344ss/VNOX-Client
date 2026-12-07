use super::{ConnState, UiState, VoiceStatus, VoiceUiState};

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

#[test]
fn leaving_discards_room_snapshot_that_will_no_longer_receive_updates() {
    let mut ui = connected();
    ui.voice_target = Some("old".into());
    ui.channels.push(crate::ui::state::Channel {
        id: "old".into(),
        name: "Old".into(),
        kind: "voice".into(),
        guild_id: None,
        parent_id: None,
        position: 0,
        members: vec!["alice".into()],
    });
    assert_eq!(ui.take_voice_leave_targets(), ["old"]);
    assert!(ui.channels[0].members.is_empty());
}

#[test]
fn revoked_room_discards_members_and_pending_join_without_touching_other_rooms() {
    let mut ui = connected();
    ui.voice_target = Some("revoked".into());
    ui.pending_voice_join = Some("revoked".into());
    for id in ["revoked", "unrelated"] {
        ui.channels.push(crate::ui::state::Channel {
            id: id.into(),
            name: id.into(),
            kind: "voice".into(),
            guild_id: None,
            parent_id: None,
            position: 0,
            members: vec!["alice".into()],
        });
    }
    ui.revoke_voice_room("revoked");
    assert!(ui.channels[0].members.is_empty());
    assert_eq!(ui.channels[1].members, ["alice"]);
    assert!(ui.voice_target.is_none());
    assert!(ui.pending_voice_join.is_none());
}
