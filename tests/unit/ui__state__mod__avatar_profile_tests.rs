#[test]
fn central_own_profile_wins_and_logout_removes_own_remote_path() {
    let mut state = super::UiState::default();
    state.member_profiles.insert(
        "own-device".into(),
        ("account".into(), "/v1/avatars/stale".into()),
    );
    state.member_profiles.insert(
        "other-device".into(),
        ("other-account".into(), "/v1/avatars/other".into()),
    );
    state.central_account = Some(crate::net::account::AccountSummary {
        user_id: "account".into(),
        handle: "handle".into(),
        display_name: "Central Name".into(),
        avatar_url: Some("/v1/avatars/current".into()),
        profile_complete: true,
    });
    assert_eq!(
        state.avatar_path_for("own-device", "own-device").as_deref(),
        Some("/v1/avatars/current")
    );
    assert_eq!(
        state
            .avatar_path_for("other-device", "own-device")
            .as_deref(),
        Some("/v1/avatars/other")
    );
    state.central_account.as_mut().unwrap().avatar_url = None;
    assert_eq!(
        state.avatar_path_for("own-device", "own-device").as_deref(),
        Some("/v1/avatars/default-v2/account")
    );
    state.central_account = None;
    assert!(state.avatar_path_for("own-device", "own-device").is_none());
}

#[test]
fn account_avatar_resolves_cached_device_profile_deterministically() {
    let mut state = super::UiState::default();
    state.member_profiles.insert(
        "device-z".into(),
        ("account".into(), "/v1/avatars/z".into()),
    );
    state.member_profiles.insert(
        "device-a".into(),
        ("account".into(), "/v1/avatars/a".into()),
    );
    assert_eq!(
        state.avatar_path_for("account", "own").as_deref(),
        Some("/v1/avatars/a")
    );
    assert!(state.avatar_path_for("missing", "own").is_none());
}
