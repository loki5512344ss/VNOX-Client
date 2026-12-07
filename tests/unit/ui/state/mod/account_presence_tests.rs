#[test]
fn account_row_remains_until_last_device_leaves_in_both_orders() {
    for reverse in [false, true] {
        let mut state = super::UiState::default();
        state
            .member_profiles
            .insert("device-a".into(), ("account".into(), String::new()));
        state
            .member_profiles
            .insert("device-b".into(), ("account".into(), String::new()));
        let mut devices = vec!["device-a".to_owned(), "device-b".to_owned()];
        assert_eq!(state.account_members(&devices).len(), 1);
        devices.remove(usize::from(reverse));
        assert_eq!(state.account_members(&devices).len(), 1);
        devices.clear();
        assert!(state.account_members(&devices).is_empty());
    }
}
