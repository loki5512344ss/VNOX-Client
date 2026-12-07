//! Finish-wave2 keyboard acceptance: runtime for existing globals, source contracts
//! for new/local API. RED is run by the coordinating session (no Cargo here).
use slint::{
    ComponentHandle,
    platform::{
        Platform, PlatformError, WindowAdapter, WindowEvent,
        software_renderer::{MinimalSoftwareWindow, RepaintBufferType},
    },
};
use std::{cell::RefCell, rc::Rc};

#[allow(
    clippy::todo,
    clippy::unwrap_used,
    clippy::panic,
    reason = "Slint-generated implementation contains internal invariant checks"
)]
mod generated {
    slint::include_modules!();
}
use generated::{
    ChatState, MainWindow, MessageItem, NavState, SessionState, SettingsState, VoiceState,
};

struct Headless(Rc<MinimalSoftwareWindow>);
impl Platform for Headless {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, PlatformError> {
        Ok(self.0.clone())
    }
}

fn runtime(check: impl FnOnce(MainWindow, Rc<MinimalSoftwareWindow>) + Send + 'static) {
    // A fresh thread also gives each test a fresh Slint platform/global context.
    std::thread::spawn(move || {
        let surface = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
        slint::platform::set_platform(Box::new(Headless(surface.clone()))).unwrap();
        let window = MainWindow::new().unwrap();
        window
            .global::<SessionState>()
            .set_account_authenticated(true);
        window
            .global::<SessionState>()
            .set_node_name("Keyboard fixture".into());
        window.global::<NavState>().set_show_chat(true);
        window.show().unwrap();
        surface.set_size(slint::PhysicalSize::new(1280, 800));
        window
            .window()
            .dispatch_event(WindowEvent::WindowActiveChanged(true));
        slint::platform::update_timers_and_animations();
        check(window, surface);
    })
    .join()
    .unwrap();
}

fn press(window: &MainWindow, text: impl Into<slint::SharedString>) {
    let text = text.into();
    window
        .window()
        .dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
    window
        .window()
        .dispatch_event(WindowEvent::KeyReleased { text });
    slint::platform::update_timers_and_animations();
}

fn chord(window: &MainWindow, modifiers: &[slint::platform::Key], text: &str) {
    for &key in modifiers {
        window
            .window()
            .dispatch_event(WindowEvent::KeyPressed { text: key.into() });
    }
    press(window, text);
    for &key in modifiers.iter().rev() {
        window
            .window()
            .dispatch_event(WindowEvent::KeyReleased { text: key.into() });
    }
}

#[test]
fn root_shortcuts_dispatch_once_in_both_layouts_and_cases() {
    runtime(|window, _| {
        use slint::platform::Key::{Alt, Control, Shift};
        let calls = Rc::new(RefCell::new(Vec::new()));
        let observed = calls.clone();
        window
            .global::<SettingsState>()
            .on_open_settings(move || observed.borrow_mut().push("settings"));
        let observed = calls.clone();
        window
            .global::<NavState>()
            .on_show_home_view(move || observed.borrow_mut().push("home"));
        let observed = calls.clone();
        window
            .global::<VoiceState>()
            .on_toggle_mic(move || observed.borrow_mut().push("mic"));
        let observed = calls.clone();
        window
            .global::<VoiceState>()
            .on_toggle_deafen(move || observed.borrow_mut().push("deafen"));
        let observed = calls.clone();
        window
            .global::<VoiceState>()
            .on_leave_voice(move || observed.borrow_mut().push("leave"));
        window.global::<VoiceState>().set_voice_connected(true);
        for (keys, variants, expected) in [
            (vec![Control], vec![",", "б", "Б"], "settings"),
            (vec![Control, Alt], vec!["h", "H", "р", "Р"], "home"),
            (vec![Control, Shift], vec!["m", "M", "ь", "Ь"], "mic"),
            (vec![Control, Shift], vec!["d", "D", "в", "В"], "deafen"),
            (vec![Control, Shift], vec!["h", "H", "р", "Р"], "leave"),
        ] {
            for text in variants {
                calls.borrow_mut().clear();
                chord(&window, &keys, text);
                assert_eq!(&*calls.borrow(), &[expected], "shortcut {keys:?}+{text}");
            }
        }
    });
}

#[test]
fn ctrl_period_toggles_members_twice_without_changing_draft() {
    runtime(|window, _| {
        use slint::platform::Key::Control;
        window
            .global::<ChatState>()
            .set_input_text("keep draft".into());
        for text in [".", "ю", "Ю"] {
            window.global::<ChatState>().set_members_visible(true);
            chord(&window, &[Control], text);
            assert!(
                !window.global::<ChatState>().get_members_visible(),
                "Ctrl+{text} closes members"
            );
            chord(&window, &[Control], text);
            assert!(
                window.global::<ChatState>().get_members_visible(),
                "Ctrl+{text} reopens members"
            );
            assert_eq!(window.global::<ChatState>().get_input_text(), "keep draft");
        }
    });
}

#[test]
fn text_size_shortcuts_use_settings_callback_and_respect_limits() {
    runtime(|window, _| {
        use slint::platform::Key::Control;
        let calls = Rc::new(RefCell::new(Vec::new()));
        let observed = calls.clone();
        let weak = window.as_weak();
        window
            .global::<SettingsState>()
            .on_text_size_changed(move |value| {
                observed.borrow_mut().push(value);
                weak.unwrap().global::<SettingsState>().set_text_size(value);
            });
        for (initial, key, expected) in [
            (16.0, "=", 17.0),
            (16.0, "+", 17.0),
            (16.0, "-", 15.0),
            (20.0, "0", 16.0),
            (22.0, "=", 22.0),
            (12.0, "-", 12.0),
        ] {
            window.global::<SettingsState>().set_text_size(initial);
            calls.borrow_mut().clear();
            chord(&window, &[Control], key);
            assert_eq!(
                window.global::<SettingsState>().get_text_size(),
                expected,
                "Ctrl+{key} from {initial}"
            );
            if initial != expected {
                assert_eq!(
                    &*calls.borrow(),
                    &[expected],
                    "persist size through existing callback once"
                );
            }
        }
    });
}

fn focus_composer(window: &MainWindow, surface: &MinimalSoftwareWindow) {
    let mut pixels = slint::SharedPixelBuffer::<slint::Rgb8Pixel>::new(1280, 800);
    window.window().request_redraw();
    surface.draw_if_needed(|renderer| {
        renderer.render(pixels.make_mut_slice(), 1280);
    });
    let position = slint::LogicalPosition::new(450.0, 755.0);
    window.window().dispatch_event(WindowEvent::PointerPressed {
        position,
        button: slint::platform::PointerEventButton::Left,
    });
    window
        .window()
        .dispatch_event(WindowEvent::PointerReleased {
            position,
            button: slint::platform::PointerEventButton::Left,
        });
    press(window, "x");
    assert_eq!(
        window.global::<ChatState>().get_input_text(),
        "x",
        "fixture focuses real composer"
    );
    window.global::<ChatState>().set_input_text("".into());
}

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
