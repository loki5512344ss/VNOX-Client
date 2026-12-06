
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
    let mut ui = UiState::default();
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
