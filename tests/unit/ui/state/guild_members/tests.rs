use super::UiState;
use vnox_client::proto::{payloads::GuildMemberInfoPayload, types::NetEvent};

#[test]
fn primary_roles_are_scoped_to_guild_and_resolved_through_account_identity() {
    let mut state = UiState::default();
    state
        .member_profiles
        .insert("device".into(), ("account".into(), String::new()));
    crate::ui::home::events::social_handle(
        &mut state,
        NetEvent::GuildMemberList {
            guild_id: "guild".into(),
            members: vec![GuildMemberInfoPayload {
                user_id: "account".into(),
                role_name: "Moderators".into(),
                ..Default::default()
            }],
        },
    );
    assert_eq!(state.primary_role(Some("guild"), "device"), "Moderators");
    assert_eq!(state.primary_role(Some("other"), "device"), "");
    assert_eq!(state.primary_role(None, "device"), "");
    crate::ui::home::events::social_handle(
        &mut state,
        NetEvent::GuildMemberList {
            guild_id: "guild".into(),
            members: vec![],
        },
    );
    assert_eq!(state.primary_role(Some("guild"), "device"), "");
}

#[test]
fn role_groups_precede_presence_and_members_are_not_duplicated() {
    use crate::ui::chat::models::members::groups::{bucket, groups};
    use crate::ui::slint::MemberItem;
    let members = vec![
        MemberItem {
            role_name: "Moderators".into(),
            presence: "offline".into(),
            ..Default::default()
        },
        MemberItem {
            presence: "online".into(),
            ..Default::default()
        },
        MemberItem {
            role_name: "Artists".into(),
            presence: "idle".into(),
            ..Default::default()
        },
        MemberItem {
            presence: "offline".into(),
            ..Default::default()
        },
        MemberItem::default(),
    ];
    assert_eq!(
        groups(&members),
        ["role:Artists", "role:Moderators", "online", "offline", ""]
    );
    assert_eq!(
        members.iter().map(bucket).collect::<Vec<_>>(),
        ["role:Moderators", "online", "role:Artists", "offline", ""]
    );
}
