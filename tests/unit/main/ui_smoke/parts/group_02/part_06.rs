fn node_administration(
    window: &MainWindow,
    state: &Rc<RefCell<AppState>>,
    surface: &MinimalSoftwareWindow,
    sync: &impl Fn(),
    scale: u32,
) {
    // Synthetic node administrator: no real Central account or gateway is used.
    window
        .global::<crate::ui::slint::SettingsState>()
        .set_settings_open(false);
    surface.set_size(PhysicalSize::new(1280 * scale, 800 * scale));
    {
        let mut s = state.borrow_mut();
        s.ui.conn = ConnState::Connected {
            session_id: "admin-fixture".into(),
            node_name: "QA node".into(),
        };
        s.ui.node_admin = true;
        s.ui.central_account = Some(net::account::AccountSummary {
            user_id: "f10ca6c3-296a-40f6-a420-8a097d401e26".into(),
            handle: "qa_fixture".into(),
            display_name: "QA fixture".into(),
            avatar_url: Some("fixture-only-no-network".into()),
            profile_complete: false,
        });
        s.ui.active_guild_id = None;
        s.ui.browsing_dms = false;
    }
    sync();
    assert!(
        window
            .global::<crate::ui::slint::NavState>()
            .get_node_admin()
    );
    render(window, surface, "node-admin-sidebar");
    window
        .global::<crate::ui::slint::NavState>()
        .invoke_open_channel_menu("".into(), 300.0, 120.0);
    sync();
    assert!(
        window
            .global::<crate::ui::slint::NavState>()
            .get_management_menu_open()
    );
    window
        .global::<crate::ui::slint::NavState>()
        .invoke_management_menu_chosen("voice".into());
    sync();
    assert!(
        window
            .global::<crate::ui::slint::NavState>()
            .get_channel_admin_open(),
        "the create menu must open the voice dialog"
    );
    assert_eq!(
        window
            .global::<crate::ui::slint::NavState>()
            .get_channel_admin_kind(),
        "voice"
    );
    window
        .global::<crate::ui::slint::NavState>()
        .invoke_channel_admin_name_edited("QA voice room".into());
    sync();
    render(window, surface, "node-admin-create-voice");
    window
        .global::<crate::ui::slint::NavState>()
        .invoke_channel_admin_submit();
    sync();
    assert!(
        window
            .global::<crate::ui::slint::NavState>()
            .get_channel_admin_busy()
    );
    {
        let mut s = state.borrow_mut();
        ui::dialogs::server::channels::receive(
            &mut s.ui,
            &crate::proto::types::NetEvent::Error {
                code: 1,
                message: "QA permission denied".into(),
            },
        );
    }
    sync();
    assert!(
        !window
            .global::<crate::ui::slint::NavState>()
            .get_channel_admin_busy()
    );
    assert_eq!(
        window
            .global::<crate::ui::slint::NavState>()
            .get_channel_admin_name(),
        "QA voice room"
    );
    assert!(
        !window
            .global::<crate::ui::slint::NavState>()
            .get_channel_admin_error()
            .is_empty()
    );
    render(window, surface, "node-admin-error");
    window
        .global::<crate::ui::slint::NavState>()
        .invoke_channel_admin_cancel();
    sync();
    render(window, surface, "node-admin-before-rename");
    window
        .global::<crate::ui::slint::NavState>()
        .invoke_rename_global_channel("general".into());
    sync();
    assert!(
        window
            .global::<crate::ui::slint::NavState>()
            .get_channel_admin_open()
    );
    render(window, surface, "node-admin-rename");
    window
        .global::<crate::ui::slint::NavState>()
        .invoke_channel_admin_cancel();
    sync();
    render(window, surface, "node-admin-before-delete");
    window
        .global::<crate::ui::slint::NavState>()
        .invoke_delete_global_channel("general".into());
    sync();
    assert!(
        window
            .global::<crate::ui::slint::NavState>()
            .get_channel_admin_open()
    );
    assert!(
        !window
            .global::<crate::ui::slint::NavState>()
            .get_channel_admin_busy(),
        "opening delete must only ask for confirmation"
    );
    render(window, surface, "node-admin-delete-confirm");
    window
        .global::<crate::ui::slint::NavState>()
        .invoke_channel_admin_cancel();
    sync();
    render(window, surface, "node-admin-before-text");
    window
        .global::<crate::ui::slint::NavState>()
        .invoke_open_channel_menu("".into(), 300.0, 120.0);
    sync();
    window
        .global::<crate::ui::slint::NavState>()
        .invoke_management_menu_chosen("text".into());
    sync();
    assert!(
        window
            .global::<crate::ui::slint::NavState>()
            .get_channel_admin_open()
    );
    assert_eq!(
        window
            .global::<crate::ui::slint::NavState>()
            .get_channel_admin_kind(),
        "text"
    );
    render(window, surface, "node-admin-create-text");
    state.borrow_mut().ui.node_admin = false;
    ui::dialogs::server::channels::tick(&mut state.borrow_mut().ui);
    sync();
    assert!(
        !window
            .global::<crate::ui::slint::NavState>()
            .get_node_admin()
    );
    assert!(
        !window
            .global::<crate::ui::slint::NavState>()
            .get_channel_admin_open()
    );
}
