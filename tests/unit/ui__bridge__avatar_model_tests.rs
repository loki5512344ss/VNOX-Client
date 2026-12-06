#[test]
fn empty_avatars_do_not_replace_unchanged_message_and_member_models() {
    let message = super::MessageItem::default();
    assert!(super::same_message(
        &message,
        &super::MessageItem::default()
    ));
    let member = crate::ui::slint::MemberItem::default();
    assert!(crate::ui::chat::models::members::same_member(
        &member,
        &crate::ui::slint::MemberItem::default()
    ));
    let changed = crate::ui::slint::MemberItem {
        has_avatar: true,
        ..Default::default()
    };
    assert!(!crate::ui::chat::models::members::same_member(
        &member, &changed
    ));
}

struct MessageTestPlatform;

impl slint::platform::Platform for MessageTestPlatform {
    fn create_window_adapter(
        &self,
    ) -> Result<std::rc::Rc<dyn slint::platform::WindowAdapter>, slint::PlatformError> {
        use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType};
        Ok(MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer))
    }
}

fn message_window() -> super::MainWindow {
    slint::platform::set_platform(Box::new(MessageTestPlatform)).unwrap();
    super::MainWindow::new().unwrap()
}

fn message(id: &str, author: &str, timestamp: i64) -> crate::ui::state::ChatMessage {
    crate::ui::state::ChatMessage {
        message_id: id.into(),
        sender_id: author.into(),
        content: "  **Привет** 👩🏽‍💻 cafe\u{301}\nhttps://example.org/path\n\t".into(),
        timestamp,
        edited: false,
        reactions: Default::default(),
        reply_to: None,
    }
}

#[test]
fn message_model_grouping_obeys_strict_five_minutes_author_day_and_reply() {
    use slint::{ComponentHandle, Model};
    let window = message_window();
    let state = crate::ui::state::UiState::default();
    let base = chrono::DateTime::parse_from_rfc3339("2026-12-07T12:00:00Z")
        .unwrap()
        .timestamp_millis();
    let mut actual = Vec::new();
    for (gap, author, reply) in [
        (0, "alice", false),
        (299_999, "alice", false),
        (300_000, "alice", false),
        (300_001, "alice", false),
        (1, "bob", false),
        (1, "alice", true),
        (-1, "alice", false),
    ] {
        let first = message("first", "alice", base);
        let mut second = message("second", author, base + gap);
        second.reply_to = reply.then(|| "first".into());
        super::set_messages(&window, &state, &[first, second], "alice");
        let rows = window
            .global::<crate::ui::slint::ChatState>()
            .get_messages();
        assert!(rows.row_data(0).unwrap().show_author);
        actual.push(rows.row_data(1).unwrap().show_author);
    }
    assert_eq!(actual, [false, false, true, true, true, true, true]);
}

#[test]
fn local_midnight_breaks_message_model_group_with_one_second_gap() {
    use chrono::TimeZone;
    use slint::{ComponentHandle, Model};
    let window = message_window();
    let state = crate::ui::state::UiState::default();
    let midnight = chrono::Local
        .with_ymd_and_hms(2026, 12, 7, 0, 0, 0)
        .single()
        .unwrap()
        .timestamp_millis();
    super::set_messages(
        &window,
        &state,
        &[
            message("before", "alice", midnight - 1_000),
            message("after", "alice", midnight),
        ],
        "alice",
    );
    let rows = window
        .global::<crate::ui::slint::ChatState>()
        .get_messages();
    assert!(rows.row_data(1).unwrap().show_author);
}

#[test]
fn copy_source_keeps_original_unicode_whitespace_and_attachment_descriptor() {
    use slint::{ComponentHandle, Model};
    let window = message_window();
    let state = crate::ui::state::UiState::default();
    let first = message("unicode", "alice", 1_000);
    let mut attachment = message("attachment", "alice", 2_000);
    attachment.content = "vnox-attachment:raw-descriptor".into();
    super::set_messages(
        &window,
        &state,
        &[first.clone(), attachment.clone()],
        "alice",
    );
    let rows = window
        .global::<crate::ui::slint::ChatState>()
        .get_messages();
    assert_eq!(rows.row_data(0).unwrap().media_source, first.content);
    assert_eq!(rows.row_data(1).unwrap().media_source, attachment.content);
    assert_eq!(rows.row_data(1).unwrap().content, "");
}

#[test]
fn appending_message_preserves_model_identity_and_previous_row() {
    use slint::{ComponentHandle, Model};
    let window = message_window();
    let state = crate::ui::state::UiState::default();
    let first = message("first", "alice", 1_000);
    super::set_messages(&window, &state, std::slice::from_ref(&first), "alice");
    let before = window
        .global::<crate::ui::slint::ChatState>()
        .get_messages();
    let original = before.row_data(0).unwrap();
    super::set_messages(
        &window,
        &state,
        &[first, message("second", "alice", 2_000)],
        "alice",
    );
    let after = window
        .global::<crate::ui::slint::ChatState>()
        .get_messages();
    assert!(
        before == after,
        "appending must preserve focused TextInput selection"
    );
    assert_eq!(after.row_count(), 2);
    assert!(super::same_message(&original, &after.row_data(0).unwrap()));
}

#[test]
fn extracted_links_preserve_balanced_parentheses_inside_url_paths() {
    use slint::Model;
    let url = "https://en.wikipedia.org/wiki/Function_(mathematics)";
    for content in [url.to_owned(), format!("Reference: ({url})")] {
        let actual: Vec<String> = super::links(&content)
            .iter()
            .map(|link| link.to_string())
            .collect();
        assert_eq!(
            actual,
            [url],
            "URL path must retain its balanced parentheses"
        );
    }
}
