
use super::{UiState};

#[test]
fn channel_and_dm_drafts_are_isolated_even_when_ids_match() {
    let mut state = UiState::default();
    state.select_text_channel("same-id".into());
    state.remember_draft("channel draft".into());
    state.select_dm("same-id".into());
    assert!(state.chat_input.is_empty());
    state.remember_draft("private draft".into());
    state.select_text_channel("same-id".into());
    assert_eq!(state.chat_input, "channel draft");
    state.select_dm("same-id".into());
    assert_eq!(state.chat_input, "private draft");
}

#[test]
fn browsing_text_and_dm_preserves_voice_target() {
    let mut state = UiState {
        voice_target: Some("voice-room".into()),
        showing_voice: true,
        ..UiState::default()
    };
    state.select_text_channel("general".into());
    assert_eq!(state.voice_target.as_deref(), Some("voice-room"));
    assert!(!state.showing_voice);
    state.select_dm("dm-id".into());
    assert_eq!(state.voice_target.as_deref(), Some("voice-room"));
}

#[test]
fn sending_clears_only_current_draft() {
    let mut state = UiState::default();
    state.select_text_channel("a".into());
    state.remember_draft("keep".into());
    state.select_text_channel("b".into());
    state.remember_draft("send".into());
    state.remember_draft(String::new());
    state.select_text_channel("a".into());
    assert_eq!(state.chat_input, "keep");
    state.select_text_channel("b".into());
    assert!(state.chat_input.is_empty());
}
#[test]
fn leaving_server_does_not_expose_drafts_to_next_server() {
    let mut state = UiState::default();
    state.select_text_channel("general".into());
    state.remember_draft("private to server A".into());
    state.clear_server_conversations();
    state.select_text_channel("general".into());
    assert!(state.chat_input.is_empty());
    assert!(state.drafts.is_empty());
}
