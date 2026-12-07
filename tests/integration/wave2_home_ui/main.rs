//! Visible Home/DM affordance regressions; the build validates Slint syntax.
const FRIENDS: &str = include_str!("../../../src/ui/slint/home/friends/friends-panel.slint");
const CHAT: &str = include_str!("../../../src/ui/slint/chat/chat-panel.slint");
const HOME: &str = include_str!("../../../src/ui/slint/home/home-state.slint");
#[path = "../../../src/ui/chat/behavior.rs"]
#[allow(
    dead_code,
    reason = "Only DM policies are exercised in this test target"
)]
mod behavior;

#[test]
fn local_quote_limits_unicode_snippet_and_preserves_body() {
    let content = "Ж".repeat(100);
    let quoted = behavior::quoted_dm_text("Maya\nChen", &content, "  reply\nsecond line");
    let (quote, body) = behavior::split_dm_quote(&quoted).unwrap();
    assert_eq!(quote, format!("Maya Chen: {}", "Ж".repeat(80)));
    assert_eq!(body, "  reply\nsecond line");
    assert_eq!(behavior::split_dm_quote("ordinary\nmessage"), None);
    assert_eq!(
        behavior::split_dm_quote("> code without author\nbody"),
        None
    );
}

#[test]
fn dm_reply_is_local_while_protocol_mutations_stay_hidden() {
    let actions = behavior::message_actions(false, true, false, true);
    assert!(actions.reply);
    assert!(!actions.react && !actions.edit && !actions.delete);
}

#[test]
fn unready_dm_send_is_guarded_for_keyboard_and_button() {
    let composer =
        include_str!("../../../src/ui/slint/common/atoms/input/composer/composer-input.slint");
    let chat: String = CHAT.split_whitespace().collect();
    let composer: String = composer.split_whitespace().collect();
    // Keyboard policy is supplied by ChatPanel and enforced by the shared input.
    assert!(chat.contains("editor:=ComposerInput{"));
    assert!(chat.contains("submission-blocked:ChatState.is-dm&&!ChatState.dm-send-ready;"));
    assert!(composer.contains("ifevent.text==\"\\n\"&&!event.modifiers.shift{"));
    assert!(composer.contains("if!root.submission-blocked&&root.text!=\"\"{root.submitted();}"));
    assert_eq!(composer.matches("root.submitted()").count(), 1);
    assert!(chat.contains("submitted=>{ChatState.send-message("));
    // The pointer path must independently guard the transport callback.
    assert!(
        chat.contains(
            "clicked=>{if!ChatState.is-dm||ChatState.dm-send-ready{ChatState.send-message("
        )
    );
    assert_eq!(chat.matches("ChatState.send-message(").count(), 2);
}

#[test]
fn shield_is_icon_only_and_keeps_encryption_details() {
    fn body<'a>(source: &'a str, marker: &str) -> &'a str {
        let tail = source.split_once(marker).expect("component must exist").1;
        let mut depth = 1;
        for (index, ch) in tail.char_indices() {
            match ch {
                '{' => depth += 1,
                '}' => depth -= 1,
                _ => {}
            }
            if depth == 0 {
                return &tail[..index];
            }
        }
        panic!("unclosed component: {marker}");
    }
    let dm = body(CHAT, "if ChatState.is-dm : VerticalLayout {");
    let shield = body(dm, "ActionButton {");
    let shield: String = shield.split_whitespace().collect();
    assert!(shield.contains("icon:\"shield-check\";"));
    assert!(shield.contains("Encryptionneedsattention"));
    assert!(shield.contains("End-to-endencrypted"));
    assert!(!shield.contains("labeled:") || shield.contains("labeled:false;"));
    assert!(shield.contains("clicked=>{encryption.show();}"));
    assert!(shield.contains("encryption:=PopupWindow{"));
    assert!(shield.contains("EncryptionDetails{"));
    let button = include_str!("../../../src/ui/slint/common/atoms/buttons/action-button.slint");
    assert!(button.contains("in property <bool> labeled: false;"));
    assert!(button.contains("visible: root.icon == \"\" || root.labeled;"));
    let symbol = include_str!("../../../src/ui/slint/common/atoms/display/symbol.slint");
    assert!(symbol.contains(
        "kind == \"shield-check\" ? @image-url(\"../../../assets/icons/shield-check.svg\")"
    ));
}

#[test]
fn preview_share_screen_registers_a_visible_picker() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/ui_preview");
    let source: String = std::fs::read_dir(&root)
        .unwrap()
        .chain(std::fs::read_dir(root.join("bindings")).unwrap())
        .chain(std::fs::read_dir(root.join("navigation")).unwrap())
        .filter_map(Result::ok)
        .filter(|entry| entry.path().extension().is_some_and(|ext| ext == "rs"))
        .map(|entry| std::fs::read_to_string(entry.path()).unwrap())
        .collect();
    assert!(
        source.contains("on_open_screen_share"),
        "preview Share screen must have a handler"
    );
    assert!(
        source.contains("ScreenShareWindow::new"),
        "preview must open the actual source picker"
    );
}

#[test]
fn dm_failure_and_security_state_are_visible_beside_composer() {
    assert!(CHAT.contains("text: ChatState.dm-error"));
    assert!(CHAT.contains("text: ChatState.dm-key-warning"));
    let details = include_str!("../../../src/ui/slint/chat/details/encryption-details.slint");
    assert!(details.contains("CheckBox"));
    assert!(details.contains("confirmed"));
    assert!(details.contains("cancel-focus.focus()"));
}

#[allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::todo,
    reason = "Slint-generated test component code"
)]
mod generated {
    slint::slint! {
        #[edition = "1.19"]
        import { FriendsPanel } from "../../../src/ui/slint/home/friends/friends-panel.slint";
        import { ChatPanel } from "../../../src/ui/slint/chat/chat-panel.slint";
        export { HomeState } from "../../../src/ui/slint/home/home-state.slint";
        export { ChatState } from "../../../src/ui/slint/chat/chat-state.slint";
        export component HomeWindow inherits Window {
            width: 1000px; height: 600px;
            in-out property <bool> show-chat;
            if !root.show-chat : FriendsPanel { }
            if root.show-chat : ChatPanel { window-width: 1000px; }
        }
    }
}

#[test]
fn clicking_add_tab_changes_the_visible_home_state() {
    use slint::ComponentHandle;
    use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType};
    use slint::platform::{
        Platform, PlatformError, PointerEventButton, WindowAdapter, WindowEvent,
    };
    use std::rc::Rc;
    struct Headless(Rc<MinimalSoftwareWindow>);
    impl Platform for Headless {
        fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, PlatformError> {
            Ok(self.0.clone())
        }
    }
    let surface = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
    slint::platform::set_platform(Box::new(Headless(surface.clone()))).unwrap();
    let window = generated::HomeWindow::new().unwrap();
    let weak = window.as_weak();
    window
        .global::<generated::HomeState>()
        .set_friends_active_tab("all".into());
    window
        .global::<generated::HomeState>()
        .on_friends_tab_changed(move |tab| {
            weak.unwrap()
                .global::<generated::HomeState>()
                .set_friends_active_tab(tab);
        });
    window.show().unwrap();
    surface.set_size(slint::PhysicalSize::new(1000, 600));
    let mut pixels = slint::SharedPixelBuffer::<slint::Rgb8Pixel>::new(1000, 600);
    surface.draw_if_needed(|renderer| {
        renderer.render(pixels.make_mut_slice(), 1000);
    });
    let position = slint::LogicalPosition::new(950.0, 28.0);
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
    assert_eq!(
        window
            .global::<generated::HomeState>()
            .get_friends_active_tab(),
        "add"
    );
    window.set_show_chat(true);
    let chat = &window;
    let state = chat.global::<generated::ChatState>();
    state.set_is_dm(true);
    state.set_dm_send_ready(false);
    state.set_input_text("private draft".into());
    let sends = Rc::new(std::cell::Cell::new(0));
    let observed = sends.clone();
    state.on_send_message(move |_, _| observed.set(observed.get() + 1));
    surface.draw_if_needed(|renderer| {
        renderer.render(pixels.make_mut_slice(), 1000);
    });
    for (x, y) in [(450.0, 560.0), (956.0, 560.0)] {
        let position = slint::LogicalPosition::new(x, y);
        chat.window().dispatch_event(WindowEvent::PointerPressed {
            position,
            button: PointerEventButton::Left,
        });
        chat.window().dispatch_event(WindowEvent::PointerReleased {
            position,
            button: PointerEventButton::Left,
        });
        chat.window()
            .dispatch_event(WindowEvent::KeyPressed { text: "\n".into() });
    }
    assert_eq!(
        sends.get(),
        0,
        "unready DM must not submit through keyboard or button"
    );
    assert_eq!(state.get_input_text(), "private draft");
    state.set_dm_send_ready(true);
    let position = slint::LogicalPosition::new(956.0, 560.0);
    chat.window().dispatch_event(WindowEvent::PointerPressed {
        position,
        button: PointerEventButton::Left,
    });
    chat.window().dispatch_event(WindowEvent::PointerReleased {
        position,
        button: PointerEventButton::Left,
    });
    assert_eq!(
        sends.get(),
        1,
        "the same Send button submits once encryption becomes ready"
    );
}

#[test]
fn add_friend_has_dedicated_tab_and_inline_shareable_identity() {
    assert!(FRIENDS.contains("friends-tab-changed(\"add\")"));
    assert!(FRIENDS.contains("own-account-id"));
    assert!(!FRIENDS.contains("Your own ID is in Settings"));
}

#[test]
fn friend_removal_requires_a_confirmation_step() {
    assert!(FRIENDS.contains("pending-remove-id"));
    assert!(FRIENDS.contains("Confirm removal"));
}

#[test]
fn all_dm_entry_points_can_open_the_same_account_picker() {
    assert!(HOME.contains("dm-picker-open"));
    assert!(HOME.contains("dm-candidates"));
    assert!(FRIENDS.contains("DmPicker"));
    assert!(CHAT.contains("DmPicker"));
}

#[test]
fn composer_keeps_keyboard_image_paste_without_redundant_button() {
    let composer =
        include_str!("../../../src/ui/slint/common/atoms/input/composer/composer-input.slint");
    let chat: String = CHAT.split_whitespace().collect();
    let shared: String = composer.split_whitespace().collect();
    assert!(chat.contains("editor:=ComposerInput{"));
    assert!(chat.contains("allow-image-paste:!ChatState.is-dm;"));
    assert!(chat.contains("paste-image=>{returnChatState.paste-image();}"));
    assert!(shared.contains("ifroot.allow-image-paste&&event.modifiers.control&&("));
    for key in ["v", "V", "м", "М"] {
        assert!(shared.contains(&format!("event.text==\"{key}\"")));
    }
    assert!(shared.contains("ifroot.paste-image(){returnaccept;}"));
    assert!(!CHAT.contains("text: @tr(\"Paste image\")"));
    assert!(!composer.contains("ActionButton"));
}

#[test]
fn members_toggle_supports_narrow_overlay_and_1240_inline_breakpoint() {
    assert!(CHAT.contains("1240px"));
    assert!(CHAT.contains("MembersPanel"));
    assert!(!CHAT.contains("1100px"));
}

#[test]
fn dm_shield_explains_first_use_trust_without_fake_verification() {
    assert!(CHAT.contains("EncryptionDetails"));
    assert!(CHAT.contains("actions-enabled: true"));
}
