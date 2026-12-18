#[test]
fn signed_profile_updates_existing_chat_voice_devices_without_duplicates() {
    let mut state = super::UiState::default();
    state.channels.push(super::Channel {
        id: "general".into(),
        name: "General".into(),
        kind: "text".into(),
        guild_id: None,
        parent_id: None,
        position: 0,
        members: vec!["device-a".into(), "device-b".into()],
    });
    for device in ["device-a", "device-b"] {
        state
            .member_profiles
            .insert(device.into(), ("account".into(), "/v1/avatars/old".into()));
        state.user_names.insert(device.into(), "Old Name".into());
    }
    let before = state.channels[0].members.clone();
    for device in ["device-a", "device-b"] {
        state.apply_member_profile(crate::proto::types::ProfileUpdated {
            user_id: device.into(),
            account_id: "account".into(),
            nickname: "New Name".into(),
            avatar_url: "/v1/avatars/new".into(),
            issued_at: 100,
        });
    }
    assert_eq!(state.channels[0].members, before);
    assert_eq!(state.account_members(&state.channels[0].members).len(), 1);
    assert_eq!(state.nick_for("device-a"), "New Name");
    assert_eq!(state.nick_for("device-b"), "New Name");
    assert_eq!(state.member_profiles["device-a"].1, "/v1/avatars/new");
}
