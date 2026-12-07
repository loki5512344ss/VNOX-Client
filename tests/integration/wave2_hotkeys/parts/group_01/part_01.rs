// Finish-wave2 keyboard acceptance: runtime for existing globals, source contracts
// for new/local API. RED is run by the coordinating session (no Cargo here).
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
