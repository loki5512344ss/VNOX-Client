fn editor_and_settings(
    window: &MainWindow,
    state: &Rc<RefCell<AppState>>,
    surface: &MinimalSoftwareWindow,
    sync: &impl Fn(),
) {
    // Drive the real native editor, not only the generated callback surface.
    let position = slint::LogicalPosition::new(440.0, 760.0);
    window.window().dispatch_event(WindowEvent::PointerPressed {
        position,
        button: PointerEventButton::Left,
    });
    window
        .window()
        .dispatch_event(WindowEvent::PointerReleased {
            position,
            button: PointerEventButton::Left,
        });
    window
        .window()
        .dispatch_event(WindowEvent::KeyPressed { text: "я".into() });
    window
        .window()
        .dispatch_event(WindowEvent::KeyReleased { text: "я".into() });
    assert_eq!(
        state.borrow().ui.chat_input,
        "я",
        "native typing must reach the draft state"
    );
    sync();
    assert_eq!(
        window
            .global::<crate::ui::slint::ChatState>()
            .get_input_text(),
        "я"
    );
    window
        .window()
        .dispatch_event(WindowEvent::KeyPressed { text: "\n".into() });
    window
        .window()
        .dispatch_event(WindowEvent::KeyReleased { text: "\n".into() });
    sync();
    assert!(
        window
            .global::<crate::ui::slint::ChatState>()
            .get_input_text()
            .is_empty(),
        "Enter must send and clear the editor"
    );

    window
        .global::<crate::ui::slint::ChatState>()
        .set_input_text("черновик".into());
    window
        .global::<crate::ui::slint::ChatState>()
        .invoke_input_edited("черновик".into());
    let previous_messages = window
        .global::<crate::ui::slint::ChatState>()
        .get_messages();
    for _ in 0..5 {
        sync();
    }
    assert_eq!(
        window
            .global::<crate::ui::slint::ChatState>()
            .get_input_text(),
        "черновик"
    );
    assert_eq!(state.borrow().ui.chat_input, "черновик");
    assert_eq!(
        window
            .global::<crate::ui::slint::ChatState>()
            .get_messages(),
        previous_messages,
        "unchanged data must not recreate list models"
    );
    assert_eq!(
        window
            .global::<crate::ui::slint::ChatState>()
            .get_messages()
            .row_count(),
        1
    );

    window
        .global::<crate::ui::slint::SettingsState>()
        .set_active_tab("identity".into());
    window
        .global::<crate::ui::slint::SettingsState>()
        .set_export_pass_input("not-clobbered".into());
    window
        .global::<crate::ui::slint::SettingsState>()
        .invoke_open_settings();
    sync();
    sync();
    assert!(
        window
            .global::<crate::ui::slint::SettingsState>()
            .get_settings_open()
    );
    assert_eq!(
        window
            .global::<crate::ui::slint::SettingsState>()
            .get_active_tab(),
        "identity"
    );
    assert_eq!(
        window
            .global::<crate::ui::slint::SettingsState>()
            .get_export_pass_input(),
        "not-clobbered"
    );
    // Switching native catalogs updates app messages without touching user data or drafts.
    state.borrow_mut().ui.status_msg = Some(ui::i18n::Message::with(
        "Connection lost: {reason}",
        vec![("reason", "server {reason} Settings".into())],
    ));
    let current_theme = window
        .global::<crate::ui::slint::SettingsState>()
        .get_theme_css();
    for (locale, expected) in [
        ("ru", "Соединение потеряно: server {reason} Settings"),
        ("en", "Connection lost: server {reason} Settings"),
    ] {
        slint::select_bundled_translation(locale).expect("native locale must be bundled");
        window
            .global::<crate::ui::slint::SettingsState>()
            .invoke_language_selected(locale.into());
        sync();
        assert_eq!(
            window
                .global::<crate::ui::slint::SessionState>()
                .get_status_text(),
            expected
        );
        assert_eq!(
            window
                .global::<crate::ui::slint::ChatState>()
                .get_input_text(),
            "черновик"
        );
        assert_eq!(
            window
                .global::<crate::ui::slint::SettingsState>()
                .get_export_pass_input(),
            "not-clobbered"
        );
        assert_eq!(
            window
                .global::<crate::ui::slint::SettingsState>()
                .get_theme_css(),
            current_theme
        );
        render(window, surface, &format!("settings-identity-{locale}"));
        window
            .global::<crate::ui::slint::SettingsState>()
            .set_active_tab("appearance".into());
        render(window, surface, &format!("settings-appearance-{locale}"));
        window
            .global::<crate::ui::slint::SettingsState>()
            .set_active_tab("identity".into());
    }
    state.borrow_mut().ui.status_msg = None;
    window
        .global::<crate::ui::slint::SettingsState>()
        .set_active_tab("audio".into());
    render(window, surface, "native-settings");
    window
        .global::<crate::ui::slint::SettingsState>()
        .invoke_close_settings();
    sync();
}
