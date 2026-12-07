use super::{
    AppState, ConnState, MainWindow, Rc, RefCell, UiState, identity, net, ui, wire_signals,
};

// Headless checks for native editor/state bindings and renderable shell geometry.
use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType};
use slint::platform::{Platform, PlatformError, PointerEventButton, WindowAdapter, WindowEvent};
use slint::{Model, PhysicalSize, Rgb8Pixel, SharedPixelBuffer};
use std::io::Write;

struct HeadlessPlatform {
    first_surface: Rc<MinimalSoftwareWindow>,
    first_adapter_requested: std::cell::Cell<bool>,
}
impl Platform for HeadlessPlatform {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, PlatformError> {
        if self.first_adapter_requested.replace(true) {
            Ok(MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer))
        } else {
            Ok(self.first_surface.clone())
        }
    }
}

/// Pixel density of the headless snapshots, 1 by default. `VNOX_UI_SNAPSHOT_SCALE=2` renders
/// the 1280x800 window at 2560x1600 for crisp screenshots.
fn snapshot_scale() -> u32 {
    std::env::var("VNOX_UI_SNAPSHOT_SCALE")
        .ok()
        .and_then(|value| value.parse::<u32>().ok())
        .map_or(1, |value| value.clamp(1, 4))
}

fn render(window: &MainWindow, surface: &MinimalSoftwareWindow, name: &str) {
    window.window().request_redraw();
    let size = window.window().size();
    let (width, height) = (size.width, size.height);
    let mut pixels = SharedPixelBuffer::<Rgb8Pixel>::new(width, height);
    assert!(surface.draw_if_needed(|renderer| {
        renderer.render(pixels.make_mut_slice(), width as usize);
    }));
    if let Some(directory) = std::env::var_os("VNOX_UI_SNAPSHOT_DIR") {
        std::fs::create_dir_all(&directory).unwrap();
        let mut file =
            std::fs::File::create(std::path::PathBuf::from(directory).join(format!("{name}.ppm")))
                .unwrap();
        write!(file, "P6\n{width} {height}\n255\n").unwrap();
        file.write_all(pixels.as_bytes()).unwrap();
    }
}

/// Moves to `(x, y)` and performs one complete left click, as a real pointer would.
fn click(window: &MainWindow, x: f32, y: f32) {
    let position = slint::LogicalPosition::new(x, y);
    window
        .window()
        .dispatch_event(WindowEvent::PointerMoved { position });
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
}

/// Different component roots own independent instances of the same Theme global.
/// Only the two main Theme fields touched here are restored before the smoke test continues.
fn assert_theme_globals_are_independent(main: &MainWindow) {
    use ui::slint::{ScreenShareWindow, ScreenViewerWindow, Theme, UnlockWindow, WebhookWindow};

    let other_main = MainWindow::new().unwrap();
    // SessionState properties belong to their component root.
    {
        let own = main.global::<ui::slint::SessionState>();
        let other = other_main.global::<ui::slint::SessionState>();
        let saved = own.get_account_name();
        let other_saved = other.get_account_name();
        own.set_account_name("first root".into());
        assert_eq!(other.get_account_name(), other_saved);
        other.set_account_name("second root".into());
        assert_eq!(own.get_account_name(), "first root");
        assert_eq!(other.get_account_name(), "second root");
        own.set_account_name(saved);
        other.set_account_name(other_saved);
    }
    // NavState properties belong to their component root.
    {
        let own = main.global::<ui::slint::NavState>();
        let other = other_main.global::<ui::slint::NavState>();
        let saved = own.get_active_channel_id();
        let other_saved = other.get_active_channel_id();
        own.set_active_channel_id("first root".into());
        assert_eq!(other.get_active_channel_id(), other_saved);
        other.set_active_channel_id("second root".into());
        assert_eq!(own.get_active_channel_id(), "first root");
        assert_eq!(other.get_active_channel_id(), "second root");
        own.set_active_channel_id(saved);
        other.set_active_channel_id(other_saved);
    }
    // ChatState properties belong to their component root.
    {
        let own = main.global::<ui::slint::ChatState>();
        let other = other_main.global::<ui::slint::ChatState>();
        let saved = own.get_input_text();
        let other_saved = other.get_input_text();
        own.set_input_text("first root".into());
        assert_eq!(other.get_input_text(), other_saved);
        other.set_input_text("second root".into());
        assert_eq!(own.get_input_text(), "first root");
        assert_eq!(other.get_input_text(), "second root");
        own.set_input_text(saved);
        other.set_input_text(other_saved);
    }
    // HomeState properties belong to their component root.
    {
        let own = main.global::<ui::slint::HomeState>();
        let other = other_main.global::<ui::slint::HomeState>();
        let saved = own.get_add_friend_input();
        let other_saved = other.get_add_friend_input();
        own.set_add_friend_input("first root".into());
        assert_eq!(other.get_add_friend_input(), other_saved);
        other.set_add_friend_input("second root".into());
        assert_eq!(own.get_add_friend_input(), "first root");
        assert_eq!(other.get_add_friend_input(), "second root");
        own.set_add_friend_input(saved);
        other.set_add_friend_input(other_saved);
    }
    // VoiceState properties belong to their component root.
    {
        let own = main.global::<ui::slint::VoiceState>();
        let other = other_main.global::<ui::slint::VoiceState>();
        let saved = own.get_voice_channel_name();
        let other_saved = other.get_voice_channel_name();
        own.set_voice_channel_name("first root".into());
        assert_eq!(other.get_voice_channel_name(), other_saved);
        other.set_voice_channel_name("second root".into());
        assert_eq!(own.get_voice_channel_name(), "first root");
        assert_eq!(other.get_voice_channel_name(), "second root");
        own.set_voice_channel_name(saved);
        other.set_voice_channel_name(other_saved);
    }
    // SettingsState properties belong to their component root.
    {
        let own = main.global::<ui::slint::SettingsState>();
        let other = other_main.global::<ui::slint::SettingsState>();
        let saved = own.get_theme_css();
        let other_saved = other.get_theme_css();
        own.set_theme_css("first root".into());
        assert_eq!(other.get_theme_css(), other_saved);
        other.set_theme_css("second root".into());
        assert_eq!(own.get_theme_css(), "first root");
        assert_eq!(other.get_theme_css(), "second root");
        own.set_theme_css(saved);
        other.set_theme_css(other_saved);
    }
    let webhook = WebhookWindow::new().unwrap();
    let share = ScreenShareWindow::new().unwrap();
    let viewer = ScreenViewerWindow::new().unwrap();
    let unlock = UnlockWindow::new().unwrap();

    macro_rules! theme_pair {
        ($root:expr) => {{
            let theme = $root.global::<Theme>();
            (theme.get_bg_base(), theme.get_font_size())
        }};
    }
    macro_rules! populate {
        ($root:expr, $value:expr) => {{
            let theme = $root.global::<Theme>();
            let (background, font_size) = $value;
            theme.set_bg_base(background);
            theme.set_font_size(font_size);
        }};
    }
    macro_rules! snapshot {
        () => {
            [
                theme_pair!(main),
                theme_pair!(other_main),
                theme_pair!(webhook),
                theme_pair!(share),
                theme_pair!(viewer),
                theme_pair!(unlock),
            ]
        };
    }

    let saved_main = theme_pair!(main);
    let mut expected = std::array::from_fn::<_, 6, _>(|index| {
        (
            slint::Color::from_rgb_u8(31 + index as u8, 71, 113),
            13.0 + index as f32,
        )
    });
    populate!(main, expected[0]);
    populate!(other_main, expected[1]);
    populate!(webhook, expected[2]);
    populate!(share, expected[3]);
    populate!(viewer, expected[4]);
    populate!(unlock, expected[5]);
    assert_eq!(
        snapshot!(),
        expected,
        "each root retains its own Theme values"
    );

    // Mutating the original main root cannot change any independently populated root.
    expected[0] = (slint::Color::from_rgb_u8(211, 37, 59), 21.0);
    populate!(main, expected[0]);
    assert_eq!(
        snapshot!(),
        expected,
        "main Theme changes must stay in main"
    );

    // Use the existing public production population entry point, without wiring controllers.
    let preferences = ui::appearance::AppearancePreferences {
        mode: "dark".into(),
        font_size: 19.0,
        ..ui::appearance::AppearancePreferences::default()
    };
    let resolved = preferences.resolve().unwrap();
    ui::appearance::bindings_restore(&other_main, &preferences);
    expected[1] = (resolved.colors[0].color(), resolved.font_size);
    assert_eq!(
        snapshot!(),
        expected,
        "main appearance restore is root-local"
    );

    let mut unlock_theme = ui::appearance::ThemeSpec::builtin("light");
    unlock_theme.font_size = 20.0;
    ui::appearance::apply_unlock(&unlock, &unlock_theme);
    expected[5] = (unlock_theme.colors[0].color(), unlock_theme.font_size);
    assert_eq!(
        snapshot!(),
        expected,
        "unlock appearance population is root-local"
    );

    // Each remaining root can be populated again without affecting any other root.
    expected[2] = (slint::Color::from_rgb_u8(47, 149, 83), 14.0);
    populate!(webhook, expected[2]);
    assert_eq!(
        snapshot!(),
        expected,
        "webhook Theme mutation is root-local"
    );
    expected[3] = (slint::Color::from_rgb_u8(53, 97, 173), 15.0);
    populate!(share, expected[3]);
    assert_eq!(snapshot!(), expected, "share Theme mutation is root-local");
    expected[4] = (slint::Color::from_rgb_u8(151, 67, 179), 16.0);
    populate!(viewer, expected[4]);
    assert_eq!(snapshot!(), expected, "viewer Theme mutation is root-local");

    populate!(main, saved_main);
    assert_eq!(theme_pair!(main), saved_main);
}

#[test]
fn native_shell_keeps_drafts_settings_and_models_between_ticks() {
    let surface = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
    slint::platform::set_platform(Box::new(HeadlessPlatform {
        first_surface: surface.clone(),
        first_adapter_requested: std::cell::Cell::new(false),
    }))
    .unwrap();
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let _guard = runtime.enter();
    let identity = identity::generate("Локи");
    let net = net::spawn(identity.clone());
    let mut ui = UiState {
        conn: ConnState::Connected {
            session_id: "ui-test-session".into(),
            node_name: "Сервер Локи".into(),
        },
        ..UiState::default()
    };
    ui.channels = vec![
        ui::state::Channel {
            id: "general".into(),
            name: "общий".into(),
            kind: "text".into(),
            guild_id: None,
            parent_id: None,
            position: 0,
            members: vec![identity.pubkey_hex.clone()],
        },
        ui::state::Channel {
            id: "lounge".into(),
            name: "Общая".into(),
            kind: "voice".into(),
            guild_id: None,
            parent_id: None,
            position: 0,
            members: vec![identity.pubkey_hex.clone()],
        },
    ];
    ui.user_names
        .insert(identity.pubkey_hex.clone(), identity.nickname.clone());
    ui.select_text_channel("general".into());
    ui.messages.insert("general".into(), vec![ui::state::ChatMessage {
        message_id: "fixture-message".into(), sender_id: identity.pubkey_hex.clone(),
        content: "Это содержимое создаётся только в headless-тесте. Длинное сообщение переносится по ширине окна и сохраняет естественную высоту строки без обрезки.\nНовая строка должна оставаться видимой. 😀👍❤️".into(),
        timestamp: 0, edited: false,
        reactions: [("👍".to_string(), vec!["someone-else".to_string()]), ("🔥".to_string(), vec![identity.pubkey_hex.clone(), "x".to_string()])].into_iter().collect(),
        reply_to: None,
    }]);
    let state = Rc::new(RefCell::new(AppState {
        audio_shutdown: None,
        microphone_test: None,
        device_refresh: Default::default(),
        webhooks: None,
        connection_generation: 0,
        identity,
        net,
        ui,
        audio: None,
        voice_channel: None,
        last_pipeline_config: None,
    }));
    let window = MainWindow::new().unwrap();
    assert_theme_globals_are_independent(&window);
    window
        .global::<crate::ui::slint::SessionState>()
        .set_account_authenticated(true);
    wire_signals(&window, &state);
    ui::chat::media::runtime::wire(&window, &state);
    let sync = || {
        let s = state.borrow();
        ui::app::bridge::sync_ui(
            &window,
            &s.ui,
            &s.identity.pubkey_hex,
            &s.identity.nickname,
            &s.identity.pubkey_hex,
        );
    };
    sync();
    // The local user must be listed as online, matching the status in the user panel.
    let members = window.global::<crate::ui::slint::ChatState>().get_members();
    assert_eq!(members.row_count(), 1);
    let me = members.row_data(0).unwrap();
    assert!(me.is_own);
    assert_eq!(
        me.status,
        window
            .global::<crate::ui::slint::SessionState>()
            .get_user_status()
    );
    assert_eq!(me.presence, "online");
    window.show().unwrap();
    let scale = snapshot_scale();
    window
        .window()
        .dispatch_event(WindowEvent::ScaleFactorChanged {
            scale_factor: scale as f32,
        });
    surface.set_size(PhysicalSize::new(1280 * scale, 800 * scale));
    render(&window, &surface, "native-chat");
    // Render the actual native image row and an explicit composer preview together.
    let photo_bytes: Vec<u8> = (0..160 * 100)
        .flat_map(|pixel| [(pixel % 160) as u8, 90, (pixel / 160) as u8, 255])
        .collect();
    let chat_photo =
        slint::Image::from_rgba8(SharedPixelBuffer::clone_from_slice(&photo_bytes, 160, 100));
    let original_row = window
        .global::<crate::ui::slint::ChatState>()
        .get_messages()
        .row_data(0)
        .unwrap();
    let mut media_row = original_row.clone();
    media_row.media_image = chat_photo.clone();
    media_row.media_ready = true;
    media_row.media_ratio = 1.6;
    window
        .global::<crate::ui::slint::ChatState>()
        .get_messages()
        .set_row_data(0, media_row);
    window
        .global::<crate::ui::slint::ChatState>()
        .set_pending_image(chat_photo);
    window
        .global::<crate::ui::slint::ChatState>()
        .set_has_pending_image(true);
    window
        .global::<crate::ui::slint::ChatState>()
        .set_image_status("Image ready. Send it to this channel or cancel.".into());
    render(&window, &surface, "native-chat-image-preview");
    window
        .global::<crate::ui::slint::ChatState>()
        .invoke_cancel_image();
    assert!(
        !window
            .global::<crate::ui::slint::ChatState>()
            .get_has_pending_image()
    );
    assert!(
        window
            .global::<crate::ui::slint::ChatState>()
            .get_image_status()
            .is_empty()
    );
    window
        .global::<crate::ui::slint::ChatState>()
        .get_messages()
        .set_row_data(0, original_row);
    sync();

    // Hovering reveals reactions, reply, edit and the menu; delete belongs to the menu.
    window.window().dispatch_event(WindowEvent::PointerMoved {
        position: slint::LogicalPosition::new(700.0, 120.0),
    });
    render(&window, &surface, "native-chat-hover");
    // At 1280x800 the 32px date divider puts the bar at y=88..126 (see native-chat-hover).
    // The 240px members panel anchors the bar to x=1040. The former 211px panel's
    // coordinates now hit Edit instead of Reply; keep these clicks relative to its right edge.
    let message_right = 1280.0 - 240.0;
    // The bar must stay reachable and react to the first click on its buttons.
    window.window().dispatch_event(WindowEvent::PointerMoved {
        position: slint::LogicalPosition::new(message_right - 103.0, 106.0),
    });
    click(&window, message_right - 103.0, 106.0);
    assert_eq!(
        state.borrow().ui.replying_to_message.as_deref(),
        Some("fixture-message"),
        "reply in the message action bar"
    );
    assert!(state.borrow().ui.editing_message_id.is_none());
    state.borrow_mut().ui.replying_to_message = None;
    // The actual popup gives keyboard focus to its first supported action, Reply.
    click(&window, message_right - 34.0, 106.0);
    render(&window, &surface, "native-chat-message-menu");
    window
        .window()
        .dispatch_event(WindowEvent::KeyPressed { text: "\n".into() });
    window
        .window()
        .dispatch_event(WindowEvent::KeyReleased { text: "\n".into() });
    assert_eq!(
        state.borrow().ui.replying_to_message.as_deref(),
        Some("fixture-message"),
        "reply through the message menu keyboard interaction"
    );
    state.borrow_mut().ui.replying_to_message = None;
    click(&window, message_right - 135.0, 106.0);
    render(&window, &surface, "native-chat-reaction-picker");
    assert!(
        window
            .global::<ui::slint::EmojiCatalog>()
            .get_shown()
            .row_count()
            >= 50,
        "the picker must list the bundled emoji"
    );
    // Choosing an emoji closes the picker, so the next click lands on the page again.
    click(&window, message_right - 317.0, 229.0);
    render(&window, &surface, "native-chat-before-settings");

    // Regression for the "works from the second click" defect: a button must react to its very
    // first click, even though nothing inside the window has focus yet. The settings button of
    // the user panel sits at the bottom right of the sidebar (x=65..305).
    click(&window, 284.0, 774.0);
    assert!(
        state.borrow().ui.settings_open,
        "the first click on a button must activate it"
    );
    state.borrow_mut().ui.settings_open = false;
    sync();
    // A second, different button must also react immediately. The rail's bottom
    // button now switches nodes; use the user-panel microphone button instead.
    // From the sidebar right edge: padding, settings, gap, output selector, gap,
    // then the input selector's 30px mute button. Its adjacent chevron is not mute.
    let microphone_center = 305.0 - 6.0 - 32.0 - 3.0 - 46.0 - 3.0 - 46.0 + 15.0;
    let mic_before_click = state.borrow().ui.mic_enabled;
    click(&window, microphone_center, 774.0);
    assert_eq!(
        state.borrow().ui.mic_enabled,
        !mic_before_click,
        "a click on another button must not be swallowed by focus handling"
    );
    // Restore through the same real control, without leaving later checks muted.
    click(&window, microphone_center, 774.0);
    assert_eq!(state.borrow().ui.mic_enabled, mic_before_click);
    sync();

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
        render(&window, &surface, &format!("settings-identity-{locale}"));
        window
            .global::<crate::ui::slint::SettingsState>()
            .set_active_tab("appearance".into());
        render(&window, &surface, &format!("settings-appearance-{locale}"));
        window
            .global::<crate::ui::slint::SettingsState>()
            .set_active_tab("identity".into());
    }
    state.borrow_mut().ui.status_msg = None;
    window
        .global::<crate::ui::slint::SettingsState>()
        .set_active_tab("audio".into());
    render(&window, &surface, "native-settings");
    window
        .global::<crate::ui::slint::SettingsState>()
        .invoke_close_settings();
    sync();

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
        render(&window, &surface, &format!("settings-{mode}"));
    }
    window
        .global::<crate::ui::slint::SettingsState>()
        .invoke_theme_selected("dark".into());
    let saved_background = window.global::<ui::slint::Theme>().get_bg_base();
    window
        .global::<crate::ui::slint::SettingsState>()
        .invoke_theme_selected("custom".into());
    let custom_css = include_str!("../../examples/themes/forest.css");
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
    render(&window, &surface, "settings-custom");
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
    render(&window, &surface, "settings-profile");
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
        render(&window, &surface, &format!("avatar-cropper-{locale}"));
    }
    render(&window, &surface, "avatar-cropper");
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
    render(&window, &surface, "native-voice");
    // Every screen must render with all built-in themes and the custom one, without leftovers
    // of the default palette (grey patches, wrong backgrounds). Snapshots are reviewed by eye.
    let forest = include_str!("../../examples/themes/forest.css");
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
        render(&window, &surface, &format!("theme-{mode}-voice"));
        window
            .global::<crate::ui::slint::NavState>()
            .invoke_channel_selected("general".into());
        sync();
        window.window().dispatch_event(WindowEvent::PointerMoved {
            position: slint::LogicalPosition::new(700.0, 120.0),
        });
        render(&window, &surface, &format!("theme-{mode}-chat"));
        window
            .global::<crate::ui::slint::NavState>()
            .invoke_show_friends_view();
        sync();
        render(&window, &surface, &format!("theme-{mode}-friends"));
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
    render(&window, &surface, "native-connect");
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
            render(&window, &surface, &format!("theme-grid-{mode}-{width}"));
        }
    }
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
    render(&window, &surface, "node-admin-sidebar");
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
    render(&window, &surface, "node-admin-create-voice");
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
    render(&window, &surface, "node-admin-error");
    window
        .global::<crate::ui::slint::NavState>()
        .invoke_channel_admin_cancel();
    sync();
    render(&window, &surface, "node-admin-before-rename");
    window
        .global::<crate::ui::slint::NavState>()
        .invoke_rename_global_channel("general".into());
    sync();
    assert!(
        window
            .global::<crate::ui::slint::NavState>()
            .get_channel_admin_open()
    );
    render(&window, &surface, "node-admin-rename");
    window
        .global::<crate::ui::slint::NavState>()
        .invoke_channel_admin_cancel();
    sync();
    render(&window, &surface, "node-admin-before-delete");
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
    render(&window, &surface, "node-admin-delete-confirm");
    window
        .global::<crate::ui::slint::NavState>()
        .invoke_channel_admin_cancel();
    sync();
    render(&window, &surface, "node-admin-before-text");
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
    render(&window, &surface, "node-admin-create-text");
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
    // Categories and forums are navigation only: they never request voice membership.
    {
        let mut s = state.borrow_mut();
        for (id, kind) in [("cat", "category"), ("forum", "forum"), ("odd", "unknown")] {
            s.ui.channels.push(ui::state::Channel {
                id: id.into(),
                name: id.into(),
                kind: kind.into(),
                guild_id: None,
                parent_id: None,
                position: 0,
                members: vec![],
            });
        }
    }
    let mic_before = state.borrow().ui.mic_enabled;
    for id in ["cat", "forum", "odd"] {
        window
            .global::<crate::ui::slint::NavState>()
            .invoke_channel_selected(id.into());
        let s = state.borrow();
        assert!(
            s.ui.pending_voice_join.is_none(),
            "{id} must not join voice"
        );
        assert!(!s.ui.showing_voice);
        assert_eq!(s.ui.mic_enabled, mic_before);
    }
    // Forum screens: real topic list, create form and an open topic with replies.
    {
        let mut s = state.borrow_mut();
        s.ui.active_channel = Some("forum".into());
        s.ui.active_guild_id = None;
        s.ui.browsing_dms = false;
        s.ui.showing_voice = false;
        s.ui.forum = ui::forum::ForumState::with_support(true);
        s.ui.forum.channel_id = Some("forum".into());
        s.ui.forum.joined = true;
        let author = |name: &str| crate::proto::wire::MemberInfo {
            user_id: format!("u-{name}"),
            nickname: name.into(),
            ..Default::default()
        };
        s.ui.forum.topics = (1..=3)
            .map(|i| crate::proto::wire::ForumTopic {
                topic_id: format!("t{i}"),
                channel_id: "forum".into(),
                title: format!("Тема {i}: как настроить сервер"),
                author: Some(author("Локи")),
                created_at: 1_700_000_000_000,
                updated_at: 1_700_000_000_000,
                reply_count: i,
            })
            .collect();
    }
    sync();
    assert!(
        window
            .global::<crate::ui::slint::NavState>()
            .get_show_forum()
    );
    render(&window, &surface, "forum-topics");
    {
        let mut s = state.borrow_mut();
        s.ui.forum.create();
        s.ui.forum.edit_title("Новая тема".into());
        s.ui.forum.edit_body("Первое сообщение темы.".into());
    }
    sync();
    assert!(
        window
            .global::<crate::ui::slint::ChatState>()
            .get_forum_creating()
    );
    render(&window, &surface, "forum-create");
    {
        let mut s = state.borrow_mut();
        s.ui.forum.creating = false;
        s.ui.forum.topic_id = Some("t2".into());
        s.ui.forum.posts = (1..=2)
            .map(|i| crate::proto::wire::ForumPost {
                message: Some(crate::proto::wire::ChatMessage {
                    message_id: format!("m{i}"),
                    sender_id: "u-Локи".into(),
                    content: format!("Ответ номер {i} в теме."),
                    timestamp: 1_700_000_000_000,
                    ..Default::default()
                }),
                author: Some(crate::proto::wire::MemberInfo {
                    user_id: "u-Локи".into(),
                    nickname: "Локи".into(),
                    ..Default::default()
                }),
                topic_id: "t2".into(),
                ordinal: i,
            })
            .collect();
    }
    sync();
    render(&window, &surface, "forum-topic-open");
    window.hide().unwrap();
}
use slint::ComponentHandle;
