use super::UiState;
use crate::ui::state::{Channel, DmConversation};

fn state() -> UiState {
    let mut state = UiState::default();
    for (id, guild, kind) in [
        ("guild-first", Some("guild-a"), "text"),
        ("global", None, "text"),
        ("guild-last", Some("guild-a"), "text"),
        ("forum-b", Some("guild-b"), "forum"),
        ("voice-b", Some("guild-b"), "voice"),
    ] {
        state.channels.push(Channel {
            id: id.into(),
            name: id.into(),
            kind: kind.into(),
            guild_id: guild.map(String::from),
            parent_id: None,
            position: 0,
            members: Vec::new(),
        });
    }
    state.dm_conversations.push(DmConversation {
        dm_id: "peer".into(),
        other_nickname: "Peer".into(),
        unread_count: 0,
        e2ee_enabled: true,
        other_account_id: String::new(),
        pending_message: None,
    });
    state.voice_target = Some("voice-b".into());
    state
}

#[test]
fn wave2_home_restores_last_dm_with_its_draft_and_existing_voice() {
    let mut state = state();
    state.select_dm("peer".into());
    state.remember_draft("private draft".into());
    state.select_server(None);
    state.remember_draft("public draft".into());
    state.select_home();
    assert_eq!(state.active_dm_id.as_deref(), Some("peer"));
    assert_eq!(state.chat_input, "private draft");
    assert_eq!(state.voice_target.as_deref(), Some("voice-b"));
    state.select_server(None);
    assert_eq!(state.chat_input, "public draft");
}

#[test]
fn wave2_explicit_friends_selection_replaces_remembered_dm_home_view() {
    let mut state = state();
    state.select_dm("peer".into());
    state.select_friends();
    state.select_server(None);
    state.select_home();
    assert!(state.browsing_dms);
    assert!(state.active_dm_id.is_none() && state.active_channel.is_none());
    assert_eq!(state.voice_target.as_deref(), Some("voice-b"));
}

#[test]
fn wave2_server_navigation_restores_each_exact_community_and_global_channel() {
    let mut state = state();
    assert_eq!(state.select_server(None).as_deref(), Some("global"));
    state.select_server(Some("guild-a".into()));
    state.select_text_channel("guild-last".into());
    state.remember_draft("community draft".into());
    assert_eq!(state.select_server(None).as_deref(), Some("global"));
    assert_eq!(
        state.select_server(Some("guild-a".into())).as_deref(),
        Some("guild-last")
    );
    assert_eq!(state.chat_input, "community draft");
    assert_eq!(state.voice_target.as_deref(), Some("voice-b"));
}

#[test]
fn wave2_removed_remembered_channel_falls_back_within_its_community() {
    let mut state = state();
    state.select_server(Some("guild-a".into()));
    state.select_text_channel("guild-last".into());
    state.select_home();
    state.channels.retain(|channel| channel.id != "guild-last");
    assert_eq!(
        state.select_server(Some("guild-a".into())).as_deref(),
        Some("guild-first")
    );
    assert_eq!(state.active_channel.as_deref(), Some("guild-first"));
}

#[test]
fn wave2_forum_is_a_valid_server_fallback_but_voice_is_not_auto_joined() {
    let mut state = state();
    assert_eq!(
        state.select_server(Some("guild-b".into())).as_deref(),
        Some("forum-b")
    );
    assert_eq!(state.voice_target.as_deref(), Some("voice-b"));
    assert!(state.pending_voice_join.is_none());
    assert!(
        state
            .select_server(Some("missing-community".into()))
            .is_none()
    );
    assert!(state.active_channel.is_none() && state.active_dm_id.is_none());
}
