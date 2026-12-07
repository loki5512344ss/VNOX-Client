fn appearance(
    window: &MainWindow,
    state: &Rc<RefCell<AppState>>,
    surface: &MinimalSoftwareWindow,
    sync: &impl Fn(),
) {
    // Primary cards persist immediately; secondary presets seed a custom preview until Apply.
    window
        .global::<crate::ui::slint::SettingsState>()
        .invoke_open_settings();
    sync();
    window
        .global::<crate::ui::slint::SettingsState>()
        .set_active_tab("appearance".into());
    for mode in ui::appearance::BUILTIN_THEME_IDS {
        let previous_mode = state.borrow().ui.appearance.mode.clone();
        window
            .global::<crate::ui::slint::SettingsState>()
            .invoke_theme_selected(mode.into());
        if matches!(mode, "black" | "dark" | "light") {
            assert_eq!(state.borrow().ui.appearance.mode, mode);
        } else {
            let settings = window.global::<crate::ui::slint::SettingsState>();
            assert_eq!(state.borrow().ui.appearance.mode, previous_mode);
            assert_eq!(settings.get_theme_mode(), "custom");
            assert!(settings.get_theme_preview());
            settings.invoke_apply_theme(settings.get_theme_css());
            assert_eq!(state.borrow().ui.appearance.mode, "custom");
        }
        let expected = ui::appearance::ThemeSpec::builtin(mode).colors[0].color();
        assert_eq!(window.global::<ui::slint::Theme>().get_bg_base(), expected);
        render(window, surface, &format!("settings-{mode}"));
    }
    window
        .global::<crate::ui::slint::SettingsState>()
        .invoke_theme_selected("dark".into());
    let saved_background = window.global::<ui::slint::Theme>().get_bg_base();
    window
        .global::<crate::ui::slint::SettingsState>()
        .invoke_theme_selected("custom".into());
    let custom_css = include_str!("../../../../../../examples/themes/forest.css");
    window
        .global::<crate::ui::slint::SettingsState>()
        .set_theme_css(custom_css.into());
    window
        .global::<crate::ui::slint::SettingsState>()
        .invoke_preview_theme(custom_css.into());
    assert!(
        window
            .global::<crate::ui::slint::SettingsState>()
            .get_theme_preview()
    );
    assert_eq!(
        state.borrow().ui.appearance.mode,
        "dark",
        "preview must not change applied preferences"
    );
    let custom_background = ui::appearance::parse_css(custom_css).unwrap().colors[0].color();
    assert_eq!(
        window.global::<ui::slint::Theme>().get_bg_base(),
        custom_background
    );
    render(window, surface, "settings-custom");
    window
        .global::<crate::ui::slint::SettingsState>()
        .invoke_close_settings();
    sync();
    assert_eq!(
        window.global::<ui::slint::Theme>().get_bg_base(),
        saved_background
    );
    assert!(
        !window
            .global::<crate::ui::slint::SettingsState>()
            .get_theme_preview()
    );
    window
        .global::<crate::ui::slint::SettingsState>()
        .invoke_open_settings();
    sync();
    window
        .global::<crate::ui::slint::SettingsState>()
        .set_active_tab("appearance".into());
    window
        .global::<crate::ui::slint::SettingsState>()
        .invoke_theme_selected("custom".into());
    window
        .global::<crate::ui::slint::SettingsState>()
        .invoke_apply_theme(custom_css.into());
    assert_eq!(state.borrow().ui.appearance.mode, "custom");
    window
        .global::<crate::ui::slint::SettingsState>()
        .invoke_preview_theme(":root { --vnox-bg: url(file:///no); }".into());
    assert!(
        !window
            .global::<crate::ui::slint::SettingsState>()
            .get_theme_error()
            .is_empty()
    );
    assert_eq!(
        window.global::<ui::slint::Theme>().get_bg_base(),
        custom_background,
        "invalid CSS must leave the palette intact"
    );
    window
        .global::<crate::ui::slint::SettingsState>()
        .invoke_reset_theme();
    assert_eq!(state.borrow().ui.appearance.mode, "black");
    window
        .global::<crate::ui::slint::SettingsState>()
        .set_active_tab("identity".into());
}
