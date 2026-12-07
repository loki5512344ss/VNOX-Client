#[test]
fn website_and_desktop_profile_results_update_own_ui_name_and_avatar() {
    let mut state = super::UiState::default();
    let mut user = crate::net::account::AccountSummary {
        user_id: "account".into(),
        handle: "handle".into(),
        display_name: "Old Name".into(),
        avatar_url: Some("/v1/avatars/old".into()),
        profile_complete: false,
    };
    state.apply_central_profile("device", user.clone());
    user.display_name = "Fresh Central Name".into();
    user.avatar_url = Some("/v1/avatars/fresh".into());
    state.apply_central_profile("device", user);
    assert_eq!(state.nick_for("device"), "Fresh Central Name");
    assert_eq!(
        state.avatar_path_for("device", "device").as_deref(),
        Some("/v1/avatars/fresh")
    );
    assert_eq!(state.member_profiles["device"].0, "account");
    state.central_account = None;
    assert!(state.avatar_path_for("device", "device").is_none());
}
