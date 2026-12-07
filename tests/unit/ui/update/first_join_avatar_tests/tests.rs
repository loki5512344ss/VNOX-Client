use super::{NetEvent, UiState, chat_handle};

fn net_handle() -> crate::net::NetHandle {
    let identity = crate::crypto::identity::generate("first-join-avatar-fixture");
    let trust = crate::net::trust::TrustStore::load(std::env::temp_dir().join(format!(
        "vnox-first-join-avatar-{}.json",
        uuid::Uuid::new_v4()
    )));
    crate::net::spawn_with_trust(identity, trust)
}

#[tokio::test]
async fn late_voice_events_do_not_restore_departed_members() {
    let net = net_handle();
    let mut ui = UiState {
        pending_voice_join: Some("departed".into()),
        ..Default::default()
    };
    ui.take_voice_leave_targets();
    chat_handle(
        &mut ui,
        &net,
        NetEvent::ChannelState {
            channel_id: "departed".into(),
            channel_name: "Departed".into(),
            kind: "voice".into(),
            members: vec![crate::proto::types::MemberInfo {
                user_id: "alice".into(),
                nickname: "Alice".into(),
                in_voice: true,
                account_id: String::new(),
                avatar_url: String::new(),
            }],
            voice_endpoint: String::new(),
            guild_id: None,
            parent_id: None,
            position: 0,
        },
    );
    assert!(
        ui.channels[0].members.is_empty(),
        "late acknowledgement revived a departed room"
    );
    chat_handle(
        &mut ui,
        &net,
        NetEvent::UserJoin {
            channel_id: "departed".into(),
            user_id: "bob".into(),
            nickname: "Bob".into(),
            account_id: String::new(),
            avatar_url: String::new(),
        },
    );
    assert!(
        ui.channels[0].members.is_empty(),
        "queued join revived a departed room"
    );
}

#[tokio::test]
async fn first_channel_snapshot_projects_other_member_central_avatar() {
    let net = net_handle();
    let mut ui = UiState::default();
    chat_handle(
        &mut ui,
        &net,
        NetEvent::ChannelState {
            channel_id: "general".into(),
            channel_name: "General".into(),
            kind: "voice".into(),
            members: vec![crate::proto::types::MemberInfo {
                user_id: "owner-device".into(),
                nickname: "Owner Name".into(),
                in_voice: false,
                account_id: "owner-account".into(),
                avatar_url: "/v1/avatars/owner-hash".into(),
            }],
            voice_endpoint: String::new(),
            guild_id: None,
            parent_id: None,
            position: 0,
        },
    );

    assert_eq!(ui.nick_for("owner-device"), "Owner Name");
    assert_eq!(
        ui.avatar_path_for("owner-device", "friend-device")
            .as_deref(),
        Some("/v1/avatars/owner-hash")
    );
}

#[tokio::test]
async fn live_join_projects_central_avatar_for_existing_room_member() {
    let net = net_handle();
    let mut ui = UiState {
        voice_target: Some("general".into()),
        ..Default::default()
    };
    ui.channels.push(crate::ui::state::Channel {
        id: "general".into(),
        name: "General".into(),
        kind: "voice".into(),
        guild_id: None,
        parent_id: None,
        position: 0,
        members: Vec::new(),
    });

    chat_handle(
        &mut ui,
        &net,
        NetEvent::UserJoin {
            channel_id: "general".into(),
            user_id: "owner-device".into(),
            nickname: "Owner Name".into(),
            account_id: "owner-account".into(),
            avatar_url: "/v1/avatars/owner-hash".into(),
        },
    );

    assert_eq!(ui.nick_for("owner-device"), "Owner Name");
    assert_eq!(
        ui.avatar_path_for("owner-device", "friend-device")
            .as_deref(),
        Some("/v1/avatars/owner-hash")
    );
    assert_eq!(ui.channels[0].members, ["owner-device"]);
}

#[tokio::test]
async fn successful_room_switch_discards_previous_unsubscribed_snapshot() {
    let net = net_handle();
    let mut ui = UiState {
        voice_target: Some("old".into()),
        pending_voice_join: Some("new".into()),
        ..Default::default()
    };
    ui.channels.push(crate::ui::state::Channel {
        id: "old".into(),
        name: "Old".into(),
        kind: "voice".into(),
        guild_id: None,
        parent_id: None,
        position: 0,
        members: vec!["alice".into()],
    });
    chat_handle(
        &mut ui,
        &net,
        NetEvent::ChannelState {
            channel_id: "new".into(),
            channel_name: "New".into(),
            kind: "voice".into(),
            members: vec![],
            voice_endpoint: String::new(),
            guild_id: None,
            parent_id: None,
            position: 0,
        },
    );
    assert!(
        ui.channels
            .iter()
            .find(|channel| channel.id == "old")
            .unwrap()
            .members
            .is_empty()
    );
    assert_eq!(ui.voice_target.as_deref(), Some("new"));
}
