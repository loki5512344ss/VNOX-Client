#[test]
fn empty_composer_up_edits_last_own_channel_message_only() {
    runtime(|window, surface| {
        let own = MessageItem {
            message_id: "own-last".into(),
            content: "mine".into(),
            is_own: true,
            ..Default::default()
        };
        let mut messages = vec![own];
        messages.extend((0..1000).map(|index| MessageItem {
            message_id: format!("other-{index}").into(),
            content: "theirs".into(),
            ..Default::default()
        }));
        window
            .global::<ChatState>()
            .set_messages(Rc::new(slint::VecModel::from(messages)).into());
        let edits = Rc::new(RefCell::new(Vec::new()));
        let observed = edits.clone();
        window
            .global::<ChatState>()
            .on_edit_msg(move |id| observed.borrow_mut().push(id.to_string()));
        focus_composer(&window, &surface);
        press(&window, slint::platform::Key::UpArrow);
        // Allow deferred changed handlers to drain without another key press.
        // Keep a finite bound so a stalled search fails instead of hanging.
        let pump = || {
            for _ in 0..1010 {
                slint::platform::update_timers_and_animations();
            }
        };
        pump();
        assert_eq!(&*edits.borrow(), &["own-last"]);
        press(&window, slint::platform::Key::UpArrow);
        pump();
        assert_eq!(
            &*edits.borrow(),
            &["own-last", "own-last"],
            "a second Up must restart and finish the same search exactly once"
        );
        edits.borrow_mut().clear();
        window.global::<ChatState>().set_input_text("draft".into());
        press(&window, slint::platform::Key::UpArrow);
        pump();
        assert!(
            edits.borrow().is_empty(),
            "Up in nonempty draft must keep normal editing"
        );
        assert_eq!(window.global::<ChatState>().get_input_text(), "draft");
        window.global::<ChatState>().set_is_dm(true);
        window.global::<ChatState>().set_input_text("".into());
        press(&window, slint::platform::Key::UpArrow);
        pump();
        assert!(
            edits.borrow().is_empty(),
            "Olm DMs do not support message edits"
        );
        window.global::<ChatState>().set_is_dm(false);
        window.global::<ChatState>().set_messages(
            Rc::new(slint::VecModel::from(
                (0..1000)
                    .map(|index| MessageItem {
                        message_id: format!("no-own-{index}").into(),
                        content: "theirs".into(),
                        ..Default::default()
                    })
                    .collect::<Vec<_>>(),
            ))
            .into(),
        );
        press(&window, slint::platform::Key::UpArrow);
        pump();
        assert!(
            edits.borrow().is_empty(),
            "no-own history must terminate without an edit"
        );
    });
}

// Contracts below deliberately use strings, never generated methods for new API.
fn source(path: &str) -> String {
    std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("src/ui/slint")
            .join(path),
    )
    .unwrap()
}

fn compact(text: &str) -> String {
    let (mut quoted, mut escaped) = (false, false);
    text.chars()
        .filter(|&ch| {
            let keep = quoted || !ch.is_whitespace();
            if ch == '"' && !escaped {
                quoted = !quoted;
            }
            escaped = ch == '\\' && !escaped;
            keep
        })
        .collect()
}

// Match an actual if-handler and its balanced body, independent of line wrapping.
fn handler(text: &str, condition: &[&str], effect: &str) -> bool {
    let text = compact(text);
    text.match_indices("if").any(|(start, _)| {
        let tail = &text[start + 2..];
        let Some(open) = tail.find('{') else {
            return false;
        };
        if !condition.iter().all(|part| tail[..open].contains(part)) {
            return false;
        }
        let mut depth = 1;
        for (offset, ch) in tail[open + 1..].char_indices() {
            match ch {
                '{' => depth += 1,
                '}' => depth -= 1,
                _ => {}
            }
            if depth == 0 {
                return tail[open + 1..open + 1 + offset].contains(effect);
            }
        }
        false
    })
}

#[test]
fn help_has_visible_overlay_and_ctrl_slash_wiring_without_new_rust_api() {
    let root = source("app/main-window.slint");
    assert!(
        handler(&root, &["event.modifiers.control", "\"/\""], "help"),
        "Ctrl+/ must open shortcut help"
    );
    assert!(
        root.contains("help-visible") || root.contains("help-open"),
        "help visibility must drive a rendered overlay"
    );
    assert!(
        handler(&root, &["Key.Escape", "help"], "false"),
        "Escape must dismiss help"
    );
}

#[test]
fn composer_ctrl_e_opens_real_emoji_popup_in_both_layouts() {
    let panel = source("chat/chat-panel.slint");
    assert!(
        handler(
            &panel,
            &["event.modifiers.control", "\"e\"", "\"у\""],
            "emoji-popup.show()"
        ),
        "Ctrl+E/У must open existing composer picker"
    );
}

#[test]
fn navigation_declares_and_wires_relative_channel_unread_and_server_callbacks() {
    let nav = compact(&source("nav/nav-state.slint"));
    let root = source("app/main-window.slint");
    assert!(
        nav.contains("callbacknavigate-relative(int,bool);"),
        "NavState.navigate-relative(int,bool) is the channel/unread contract"
    );
    assert!(
        nav.contains("callbackcycle-server(int);"),
        "NavState.cycle-server(int) is the server contract"
    );
    for (key, delta) in [("Key.UpArrow", "-1"), ("Key.DownArrow", "1")] {
        assert!(
            handler(
                &root,
                &["event.modifiers.alt", key],
                &format!("NavState.navigate-relative({delta},event.modifiers.shift)")
            ),
            "Alt arrows pass direction and unread flag"
        );
        assert!(
            handler(
                &root,
                &["event.modifiers.control", "event.modifiers.alt", key],
                &format!("NavState.cycle-server({delta})")
            ),
            "Ctrl+Alt arrows cycle servers"
        );
    }
}

#[test]
fn selected_message_shortcuts_wire_reply_edit_and_confirmed_delete() {
    let row = source("chat/messages/message-row.slint");
    assert!(
        handler(
            &row,
            &["\"r\"", "\"к\""],
            "root.reply-to-msg(root.message.message_id)"
        ),
        "R/К replies to focused message"
    );
    assert!(
        handler(
            &row,
            &["\"e\"", "\"у\""],
            "root.edit-msg(root.message.message_id)"
        ),
        "E/У edits focused own message"
    );
    assert!(
        handler(
            &row,
            &["Key.Delete"],
            "root.delete-msg(root.message.message_id)"
        ),
        "Delete routes through owner confirmation callback"
    );
    assert!(
        compact(&source("chat/chat-panel.slint")).contains("ChatState.pending-delete-id=id"),
        "Delete must request confirmation before transport deletion"
    );
}

#[test]
fn shift_f10_device_menu_enter_presence_and_space_voice_have_local_handlers() {
    let devices = source("common/atoms/input/devices/audio-device-button.slint");
    assert!(
        handler(
            &devices,
            &["event.modifiers.shift", "Key.F10"],
            "devices.show()"
        ),
        "Shift+F10 opens device list from focused button"
    );
    assert!(
        handler(
            &devices,
            &["event.modifiers.shift", "Key.F10"],
            "root.refresh()"
        ),
        "keyboard device menu refreshes available devices"
    );
    let user = source("nav/sidebar/user-panel.slint");
    assert!(
        handler(&user, &["\\n"], "presence-menu.show()"),
        "Enter on avatar opens presence menu"
    );
    let voice = source("voice/room/voice-panel.slint");
    assert!(
        handler(&voice, &["\" \""], "VoiceState.toggle-mic()"),
        "Space toggles mic locally in voice room focus scope"
    );
}
