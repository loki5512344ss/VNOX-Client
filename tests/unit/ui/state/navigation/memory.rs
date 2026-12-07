use super::UiState;
use crate::ui::state::{Channel, DmConversation};

#[test]
fn profile_device_uses_online_presence_instead_of_lexicographic_offline_device() {
    let mut state = UiState::default();
    let account = "22222222-2222-4222-8222-222222222222";
    for (device, status) in [("a-offline", "offline"), ("z-online", "online")] {
        state
            .member_profiles
            .insert(device.into(), (account.into(), String::new()));
        state.presences.insert(
            device.into(),
            crate::proto::types::PresenceInfo {
                user_id: device.into(),
                status: status.into(),
                custom_status: Some(device.into()),
                activity: None,
                activity_text: None,
            },
        );
    }
    let device = crate::ui::home::display::names::profile_device(&state, account);
    assert_eq!(device, "z-online");
    assert_eq!(
        state.presences[device].custom_status.as_deref(),
        Some("z-online")
    );
}

#[test]
fn disconnected_inline_profile_message_is_retained_in_the_target_draft() {
    let mut state = UiState::default();
    state.select_text_channel("source".into());
    state.remember_draft("source draft".into());
    let target = "22222222-2222-4222-8222-222222222222";
    assert_eq!(
        crate::ui::home::display::start::stage_profile_message(
            &mut state,
            target,
            "inline message",
        ),
        Some(false)
    );
    assert_eq!(state.chat_input, "inline message");
    assert_eq!(
        state
            .drafts
            .get(&format!("dm:olm:{target}"))
            .map(String::as_str),
        Some("inline message")
    );
    assert!(matches!(
        state.status_msg.as_ref(),
        Some(crate::ui::i18n::Message::App(
            "Not connected to a server. Your draft has been kept.",
            _
        ))
    ));
    state.select_text_channel("source".into());
    assert_eq!(state.chat_input, "source draft");
    state.select_dm(format!("olm:{target}"));
    assert_eq!(state.chat_input, "inline message");
}

#[test]
fn inline_profile_message_keeps_existing_target_draft_for_review() {
    let mut state = UiState::default();
    let target = "22222222-2222-4222-8222-222222222222";
    state.select_dm(format!("olm:{target}"));
    state.remember_draft("existing target draft".into());
    state.conn = crate::ui::state::ConnState::Connected {
        session_id: "fixture".into(),
        node_name: "fixture".into(),
    };
    state.select_text_channel("source".into());
    state.remember_draft("source draft".into());
    assert_eq!(
        crate::ui::home::display::start::stage_profile_message(
            &mut state,
            target,
            "inline message",
        ),
        Some(false)
    );
    assert_eq!(state.chat_input, "existing target draft\ninline message");
    assert!(matches!(
        state.status_msg.as_ref(),
        Some(crate::ui::i18n::Message::App(
            "Review your combined draft before sending.",
            _
        ))
    ));
    assert_eq!(
        state.drafts.get("channel:source").map(String::as_str),
        Some("source draft")
    );
}

#[test]
fn invalid_inline_profile_target_keeps_the_original_draft_and_card() {
    let mut state = UiState {
        chat_input: "original draft".into(),
        ..Default::default()
    };
    assert_eq!(
        crate::ui::home::display::start::stage_profile_message(
            &mut state,
            "unknown-device",
            "inline message",
        ),
        None
    );
    assert_eq!(state.chat_input, "original draft");
    assert!(state.active_dm_id.is_none());
}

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
