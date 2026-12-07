fn avatar_home_and_voice(
    window: &MainWindow,
    state: &Rc<RefCell<AppState>>,
    surface: &MinimalSoftwareWindow,
    sync: &impl Fn(),
) {
    let rgba = (0..320 * 240)
        .flat_map(|i| {
            let x = (i % 320) as u8;
            let y = (i / 320) as u8;
            [x, y, 110u8, 255u8]
        })
        .collect::<Vec<_>>();
    let photo = slint::Image::from_rgba8(
        slint::SharedPixelBuffer::<slint::Rgba8Pixel>::clone_from_slice(&rgba, 320, 240),
    );
    window
        .global::<crate::ui::slint::SessionState>()
        .set_own_avatar(photo.clone());
    window
        .global::<crate::ui::slint::SessionState>()
        .set_has_avatar(true);
    render(window, surface, "settings-profile");
    window
        .global::<crate::ui::slint::SessionState>()
        .set_avatar_source(photo.clone());
    window
        .global::<crate::ui::slint::SessionState>()
        .set_avatar_source_width(320.0);
    window
        .global::<crate::ui::slint::SessionState>()
        .set_avatar_source_height(240.0);
    window
        .global::<crate::ui::slint::SessionState>()
        .set_avatar_zoom(1.2);
    window
        .global::<crate::ui::slint::SessionState>()
        .set_avatar_offset_x(0.1);
    window
        .global::<crate::ui::slint::SessionState>()
        .set_avatar_crop_open(true);
    for locale in ["ru", "en"] {
        window
            .global::<crate::ui::slint::SettingsState>()
            .invoke_language_selected(locale.into());
        assert_eq!(
            window
                .global::<crate::ui::slint::SessionState>()
                .get_avatar_zoom(),
            1.2
        );
        assert_eq!(
            window
                .global::<crate::ui::slint::SessionState>()
                .get_avatar_offset_x(),
            0.1
        );
        assert_eq!(
            window
                .global::<crate::ui::slint::SessionState>()
                .get_own_avatar(),
            photo
        );
        assert!(
            window
                .global::<crate::ui::slint::SessionState>()
                .get_avatar_crop_open()
        );
        render(window, surface, &format!("avatar-cropper-{locale}"));
    }
    render(window, surface, "avatar-cropper");
    window
        .global::<crate::ui::slint::SessionState>()
        .invoke_cancel_avatar();
    assert!(
        !window
            .global::<crate::ui::slint::SessionState>()
            .get_avatar_crop_open()
    );
    assert_eq!(
        window
            .global::<crate::ui::slint::SessionState>()
            .get_own_avatar(),
        photo,
        "cancel must retain the current avatar"
    );
    window
        .global::<crate::ui::slint::SettingsState>()
        .invoke_close_settings();
    sync();

    state
        .borrow_mut()
        .ui
        .dm_conversations
        .push(ui::state::DmConversation {
            dm_id: "stable-dm-id".into(),
            other_nickname: "Одинаковый ник".into(),
            unread_count: 1,
            e2ee_enabled: false,
            other_account_id: String::new(),
            pending_message: None,
        });
    window
        .global::<crate::ui::slint::HomeState>()
        .invoke_dm_selected("stable-dm-id".into());
    sync();
    assert!(window.global::<crate::ui::slint::ChatState>().get_is_dm());
    assert!(
        window
            .global::<crate::ui::slint::NavState>()
            .get_show_chat()
    );
    assert!(
        window
            .global::<crate::ui::slint::ChatState>()
            .get_input_text()
            .is_empty()
    );
    state.borrow_mut().ui.dm_conversations[0].e2ee_enabled = true;
    state
        .borrow_mut()
        .ui
        .remember_draft("encrypted draft".into());
    window
        .global::<crate::ui::slint::ChatState>()
        .invoke_send_message("".into(), "encrypted draft".into());
    assert_eq!(
        state.borrow().ui.chat_input,
        "encrypted draft",
        "unsupported encrypted sends must retain the draft rather than downgrade"
    );
    assert_eq!(
        state.borrow().ui.dm_error.as_deref(),
        Some("Encrypted messaging is not ready. Your draft has been kept."),
        "the encrypted send failure must be visible in the DM error surface"
    );
    state.borrow_mut().ui.dm_error = None;
    state.borrow_mut().ui.dm_conversations[0].e2ee_enabled = false;
    window
        .global::<crate::ui::slint::NavState>()
        .invoke_channel_selected("general".into());
    sync();
    assert_eq!(
        window
            .global::<crate::ui::slint::ChatState>()
            .get_input_text(),
        "черновик"
    );
    {
        let mut state = state.borrow_mut();
        state.ui.voice_target = Some("lounge".into());
        state.ui.voice = ui::state::VoiceUiState::Active {
            channel: "lounge".into(),
        };
        state.ui.local_speaking = true;
    }
    window
        .global::<crate::ui::slint::NavState>()
        .invoke_show_voice_view();
    sync();
    assert!(
        window
            .global::<crate::ui::slint::NavState>()
            .get_show_voice()
    );
    assert!(
        window
            .global::<crate::ui::slint::VoiceState>()
            .get_voice_connected()
    );
    assert!(
        window
            .global::<crate::ui::slint::VoiceState>()
            .get_local_speaking()
    );
    let own_voice = window
        .global::<crate::ui::slint::VoiceState>()
        .get_voice_members()
        .row_data(0)
        .unwrap();
    assert!(own_voice.is_own);
    assert!(
        own_voice.speaking,
        "local speaking must highlight our own voice card"
    );
    render(window, surface, "native-voice");
}

fn themes_and_connection(
    window: &MainWindow,
    state: &Rc<RefCell<AppState>>,
    surface: &MinimalSoftwareWindow,
    sync: &impl Fn(),
    scale: u32,
) {
    // Every screen must render with all built-in themes and the custom one, without leftovers
    // of the default palette (grey patches, wrong backgrounds). Snapshots are reviewed by eye.
    let forest = include_str!("../../../../../../examples/themes/forest.css");
    for mode in ui::appearance::BUILTIN_THEME_IDS
        .into_iter()
        .chain(["custom"])
    {
        window
            .global::<crate::ui::slint::SettingsState>()
            .invoke_theme_selected(mode.into());
        if mode == "custom" {
            window
                .global::<crate::ui::slint::SettingsState>()
                .set_theme_css(forest.into());
            window
                .global::<crate::ui::slint::SettingsState>()
                .invoke_apply_theme(forest.into());
        } else if !matches!(mode, "black" | "dark" | "light") {
            let settings = window.global::<crate::ui::slint::SettingsState>();
            settings.invoke_apply_theme(settings.get_theme_css());
        }
        window
            .global::<crate::ui::slint::NavState>()
            .invoke_show_voice_view();
        sync();
        render(window, surface, &format!("theme-{mode}-voice"));
        window
            .global::<crate::ui::slint::NavState>()
            .invoke_channel_selected("general".into());
        sync();
        window.window().dispatch_event(WindowEvent::PointerMoved {
            position: slint::LogicalPosition::new(700.0, 120.0),
        });
        render(window, surface, &format!("theme-{mode}-chat"));
        window
            .global::<crate::ui::slint::NavState>()
            .invoke_show_friends_view();
        sync();
        render(window, surface, &format!("theme-{mode}-friends"));
        window
            .global::<crate::ui::slint::NavState>()
            .invoke_channel_selected("general".into());
        sync();
    }
    window
        .global::<crate::ui::slint::SettingsState>()
        .invoke_reset_theme();
    window
        .global::<crate::ui::slint::NavState>()
        .invoke_show_voice_view();
    sync();
    window
        .global::<crate::ui::slint::NavState>()
        .invoke_channel_selected("general".into());
    sync();
    assert!(
        window
            .global::<crate::ui::slint::NavState>()
            .get_show_chat()
    );
    assert!(
        window
            .global::<crate::ui::slint::VoiceState>()
            .get_voice_connected(),
        "text navigation must retain the local voice state"
    );
    state.borrow_mut().ui.conn = ConnState::Disconnected;
    sync();
    window
        .global::<crate::ui::slint::SessionState>()
        .set_address_input("127.0.0.1:7600".into());
    render(window, surface, "native-connect");
    window
        .global::<crate::ui::slint::SettingsState>()
        .set_settings_open(true);
    window
        .global::<crate::ui::slint::SettingsState>()
        .set_active_tab("appearance".into());
    for mode in ["black", "light"] {
        window
            .global::<crate::ui::slint::SettingsState>()
            .invoke_theme_selected(mode.into());
        for width in [1024, 1280, 1920] {
            surface.set_size(PhysicalSize::new(width * scale, 800 * scale));
            render(window, surface, &format!("theme-grid-{mode}-{width}"));
        }
    }
}
