#![allow(
    clippy::unwrap_used,
    reason = "Test fixtures and callback assertions fail immediately when setup or expected model data is missing."
)]

use super::*;
use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType};
use slint::platform::{Platform, PlatformError, WindowAdapter};
struct TestPlatform;
impl Platform for TestPlatform {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, PlatformError> {
        Ok(MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer))
    }
}
#[test]
fn local_message_actions_toggle_bookmarks_unread_and_prepare_an_ordinary_draft() {
    slint::platform::set_platform(Box::new(TestPlatform)).unwrap();
    let window = MainWindow::new().unwrap();
    let weak = window.as_weak();
    wire(&window, move || {
        weak.upgrade()
            .map(|window| window.global::<ChatState>().get_input_text())
            .unwrap_or_default()
    });
    let chat = window.global::<ChatState>();
    let message = MessageItem {
        message_id: "real-message-id".into(),
        sender_name: "Alice".into(),
        content: "Hello 世界".into(),
        ..Default::default()
    };
    chat.invoke_local_message_action("bookmark".into(), message.clone());
    assert_eq!(chat.get_saved_messages().row_count(), 1);
    assert_eq!(
        chat.get_saved_messages().row_data(0).unwrap().content,
        "Hello 世界"
    );
    chat.invoke_local_message_action("bookmark".into(), message.clone());
    assert_eq!(chat.get_saved_messages().row_count(), 0);
    let second = MessageItem {
        message_id: "second-id".into(),
        content: "Second message".into(),
        ..message.clone()
    };
    chat.invoke_local_message_action("bookmark".into(), message.clone());
    chat.invoke_local_message_action("bookmark".into(), second.clone());
    chat.invoke_local_message_action("bookmark".into(), message.clone());
    assert_eq!(chat.get_saved_messages().row_count(), 1);
    assert_eq!(
        chat.get_saved_messages().row_data(0).unwrap().message_id,
        "second-id"
    );
    chat.invoke_local_message_action("unread".into(), message.clone());
    assert_eq!(chat.get_unread_message_id(), "real-message-id");
    chat.invoke_local_message_action("unread".into(), message.clone());
    assert!(chat.get_unread_message_id().is_empty());
    chat.invoke_local_message_action("unread".into(), second);
    assert_eq!(chat.get_unread_message_id(), "second-id");
    chat.set_input_text("Existing draft".into());
    // Preview's real cancel-edit handler clears input; forwarding must retain the
    // previous draft even when that handler runs synchronously.
    let weak = window.as_weak();
    chat.on_cancel_edit(move || {
        if let Some(window) = weak.upgrade() {
            window.global::<ChatState>().set_input_text("".into());
        }
    });
    chat.set_editing(true);
    chat.invoke_local_message_action("forward".into(), message.clone());
    assert_eq!(chat.get_input_text(), "Existing draft\n> Alice: Hello 世界");
    assert!(!chat.get_editing());
    chat.set_input_text("".into());
    chat.invoke_local_message_action(
        "forward".into(),
        MessageItem {
            media_source: "https://example.org/real.gif".into(),
            content: "Displayed preview".into(),
            ..message
        },
    );
    assert_eq!(
        chat.get_input_text(),
        "\n> Alice: https://example.org/real.gif"
    );
    assert_eq!(
        chat.get_saved_messages().row_count(),
        1,
        "forwarding does not delete bookmarks"
    );
    // Model a production navigation callback: authoritative destination state
    // changes synchronously, while the Slint composer still shows source A.
    let drafts = Rc::new(std::cell::RefCell::new(std::collections::HashMap::from([
        ("A".to_owned(), "Source A draft".to_owned()),
        ("B".to_owned(), "Destination B draft".to_owned()),
    ])));
    let active = Rc::new(std::cell::RefCell::new("A".to_owned()));
    let backend = drafts.clone();
    let selected = active.clone();
    wire(&window, move || {
        backend
            .borrow()
            .get(&*selected.borrow())
            .unwrap()
            .as_str()
            .into()
    });
    let backend = drafts.clone();
    let selected = active.clone();
    chat.on_input_edited(move |value| {
        backend
            .borrow_mut()
            .insert(selected.borrow().clone(), value.to_string());
    });
    let selected = active.clone();
    window
        .global::<super::super::local_types::NavState>()
        .on_channel_selected(move |id| {
            *selected.borrow_mut() = id.to_string();
        });
    chat.set_input_text("Source A draft".into());
    window
        .global::<super::super::local_types::NavState>()
        .invoke_channel_selected("B".into());
    chat.invoke_local_message_action(
        "forward".into(),
        MessageItem {
            sender_name: "Alice".into(),
            content: "Forwarded text".into(),
            ..Default::default()
        },
    );
    assert_eq!(drafts.borrow()["A"], "Source A draft");
    assert_eq!(
        drafts.borrow()["B"],
        "Destination B draft\n> Alice: Forwarded text"
    );
    assert_eq!(
        chat.get_input_text(),
        "Destination B draft\n> Alice: Forwarded text"
    );
}
