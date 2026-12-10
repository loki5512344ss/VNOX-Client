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
    images_and_controls(&window, &state, &surface, &sync);
    editor_and_settings(&window, &state, &surface, &sync);
    appearance(&window, &state, &surface, &sync);
    avatar_home_and_voice(&window, &state, &surface, &sync);
    themes_and_connection(&window, &state, &surface, &sync, scale);
    node_administration(&window, &state, &surface, &sync, scale);
    forum_navigation(&window, &state, &surface, &sync);
    window.hide().unwrap();
}
use slint::ComponentHandle;

fn images_and_controls(
    window: &MainWindow,
    state: &Rc<RefCell<AppState>>,
    surface: &MinimalSoftwareWindow,
    sync: &impl Fn(),
) {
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
    render(window, surface, "native-chat-image-preview");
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
    render(window, surface, "native-chat-hover");
    // At 1280x800 the 32px date divider puts the bar at y=88..126 (see native-chat-hover).
    // The 240px members panel anchors the bar to x=1040. The former 211px panel's
    // coordinates now hit Edit instead of Reply; keep these clicks relative to its right edge.
    let message_right = 1280.0 - 240.0;
    // The bar must stay reachable and react to the first click on its buttons.
    window.window().dispatch_event(WindowEvent::PointerMoved {
        position: slint::LogicalPosition::new(message_right - 103.0, 106.0),
    });
    click(window, message_right - 103.0, 106.0);
    assert_eq!(
        state.borrow().ui.replying_to_message.as_deref(),
        Some("fixture-message"),
        "reply in the message action bar"
    );
    assert!(state.borrow().ui.editing_message_id.is_none());
    state.borrow_mut().ui.replying_to_message = None;
    // The popup starts at Add reaction; Show reactions and Edit precede Reply.
    click(window, message_right - 34.0, 106.0);
    render(window, surface, "native-chat-message-menu");
    for _ in 0..3 {
        window.window().dispatch_event(WindowEvent::KeyPressed {
            text: slint::platform::Key::DownArrow.into(),
        });
        window.window().dispatch_event(WindowEvent::KeyReleased {
            text: slint::platform::Key::DownArrow.into(),
        });
    }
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
    click(window, message_right - 135.0, 106.0);
    render(window, surface, "native-chat-reaction-picker");
    assert!(
        window
            .global::<ui::slint::EmojiCatalog>()
            .get_shown()
            .row_count()
            >= 50,
        "the picker must list the bundled emoji"
    );
    // Choosing an emoji closes the picker, so the next click lands on the page again.
    click(window, message_right - 317.0, 229.0);
    render(window, surface, "native-chat-before-settings");

    // Regression for the "works from the second click" defect: a button must react to its very
    // first click, even though nothing inside the window has focus yet. The settings button of
    // the user panel sits at the bottom right of the sidebar (x=65..305).
    click(window, 284.0, 774.0);
    assert!(
        state.borrow().ui.settings_open,
        "the first click on a button must activate it"
    );
    state.borrow_mut().ui.settings_open = false;
    sync();
    // A second, different button must also react immediately. The rail's bottom
    // button now switches nodes; use the user-panel microphone button instead.
    // From the sidebar right edge: 6px padding, then three 28px buttons without gaps
    // (microphone, output, settings). The device chevron only overlays the bottom
    // right corner, so the middle of the button is always the mute action.
    let microphone_center = 305.0 - 6.0 - 28.0 * 3.0 + 14.0;
    let mic_before_click = state.borrow().ui.mic_enabled;
    click(window, microphone_center, 774.0);
    assert_eq!(
        state.borrow().ui.mic_enabled,
        !mic_before_click,
        "a click on another button must not be swallowed by focus handling"
    );
    // Restore through the same real control, without leaving later checks muted.
    click(window, microphone_center, 774.0);
    assert_eq!(state.borrow().ui.mic_enabled, mic_before_click);
    sync();
}
