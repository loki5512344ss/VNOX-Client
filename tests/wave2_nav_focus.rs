use slint::{
    ComponentHandle,
    platform::{
        Platform, PlatformError, WindowAdapter, WindowEvent,
        software_renderer::{MinimalSoftwareWindow, RepaintBufferType},
    },
};
use std::{cell::Cell, rc::Rc};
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
    ChatState, MainWindow, NavState, SessionState, SettingsState, SwitcherState, VoiceState,
};

struct Headless {
    surface: Rc<MinimalSoftwareWindow>,
}
impl Platform for Headless {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, PlatformError> {
        Ok(self.surface.clone())
    }
}

#[test]
fn f8_resets_on_deactivation_and_keyboard_focus_transfer() {
    let surface = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
    slint::platform::set_platform(Box::new(Headless {
        surface: surface.clone(),
    }))
    .unwrap();
    let window = MainWindow::new().unwrap();
    window
        .global::<SessionState>()
        .set_account_authenticated(true);
    window
        .global::<SessionState>()
        .set_node_name("Test node".into());
    window.global::<VoiceState>().set_voice_connected(true);
    window.global::<SettingsState>().set_vad_mode(0);
    window.global::<NavState>().set_show_chat(true);
    let held = Rc::new(Cell::new(false));
    let observed = held.clone();
    window
        .global::<VoiceState>()
        .on_ptt_held(move |value| observed.set(value));
    window.show().unwrap();
    surface.set_size(slint::PhysicalSize::new(900, 600));
    window
        .window()
        .dispatch_event(WindowEvent::WindowActiveChanged(true));
    slint::platform::update_timers_and_animations();
    window.window().dispatch_event(WindowEvent::KeyPressed {
        text: slint::platform::Key::F8.into(),
    });
    assert!(held.get(), "F8 press must open the PTT gate");
    window
        .window()
        .dispatch_event(WindowEvent::WindowActiveChanged(false));
    slint::platform::update_timers_and_animations();
    assert!(!held.get(), "deactivation must reset PTT without key-up");
    window
        .window()
        .dispatch_event(WindowEvent::WindowActiveChanged(true));
    window.window().dispatch_event(WindowEvent::KeyPressed {
        text: slint::platform::Key::F8.into(),
    });
    assert!(held.get());
    window.global::<SwitcherState>().set_open(true);
    slint::platform::update_timers_and_animations();
    assert!(
        !held.get(),
        "opening a keyboard modal must reset PTT without key-up"
    );
    window.global::<SwitcherState>().set_open(false);
    slint::platform::update_timers_and_animations();
    window.window().dispatch_event(WindowEvent::KeyReleased {
        text: slint::platform::Key::F8.into(),
    });
    // Focus the real channel composer and ensure the native popup returns focus to it.
    window.global::<VoiceState>().set_voice_connected(false);
    let mut pixels = slint::SharedPixelBuffer::<slint::Rgb8Pixel>::new(900, 600);
    window.window().request_redraw();
    surface.draw_if_needed(|renderer| {
        renderer.render(pixels.make_mut_slice(), 900);
    });
    let position = slint::LogicalPosition::new(450.0, 555.0);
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
    window
        .window()
        .dispatch_event(WindowEvent::KeyPressed { text: "a".into() });
    assert_eq!(
        window.global::<ChatState>().get_input_text(),
        "a",
        "fixture must focus the channel composer"
    );
    let steps = Rc::new(Cell::new(0));
    let observed = steps.clone();
    window
        .global::<SwitcherState>()
        .on_move_selection(move |delta| observed.set(observed.get() + delta));
    window.global::<SwitcherState>().set_open(true);
    slint::platform::update_timers_and_animations();
    window.window().dispatch_event(WindowEvent::KeyPressed {
        text: slint::platform::Key::DownArrow.into(),
    });
    assert_eq!(steps.get(), 1, "one native arrow must move exactly one row");
    window.global::<SwitcherState>().set_open(false);
    slint::platform::update_timers_and_animations();
    window
        .window()
        .dispatch_event(WindowEvent::KeyPressed { text: "b".into() });
    assert_eq!(
        window.global::<ChatState>().get_input_text(),
        "ab",
        "closing Ctrl+K must restore the actual previous editor"
    );
    let sends = Rc::new(Cell::new(0));
    let observed = sends.clone();
    window
        .global::<ChatState>()
        .on_send_message(move |_, _| observed.set(observed.get() + 1));
    window
        .window()
        .dispatch_event(WindowEvent::KeyPressed { text: "\n".into() });
    assert_eq!(sends.get(), 1, "channel Enter send remains reachable");
    let clicks = Rc::new(Cell::new(0));
    let observed = clicks.clone();
    window
        .global::<NavState>()
        .on_show_friends_view(move || observed.set(observed.get() + 1));
    window.global::<NavState>().set_show_dms(true);
    window.window().request_redraw();
    surface.draw_if_needed(|renderer| {
        renderer.render(pixels.make_mut_slice(), 900);
    });
    let position = slint::LogicalPosition::new(155.0, 122.0);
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
    assert_eq!(
        clicks.get(),
        1,
        "sidebar focus scope must allow pointer activation"
    );
    let weak = window.as_weak();
    window
        .global::<SwitcherState>()
        .on_show(move || weak.unwrap().global::<SwitcherState>().set_open(true));
    window.window().dispatch_event(WindowEvent::KeyPressed {
        text: slint::platform::Key::Control.into(),
    });
    window
        .window()
        .dispatch_event(WindowEvent::KeyPressed { text: "k".into() });
    window.window().dispatch_event(WindowEvent::KeyReleased {
        text: slint::platform::Key::Control.into(),
    });
    assert!(
        window.global::<SwitcherState>().get_open(),
        "Ctrl+K must work from sidebar keyboard focus"
    );
    window.global::<SwitcherState>().set_open(false);
    window.hide().unwrap();
}
