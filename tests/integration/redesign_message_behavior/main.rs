//! Policies must also be used by the live message model and callbacks.
#[path = "../../../src/ui/chat/behavior.rs"]
mod behavior;

use behavior::{copy_text, message_actions, starts_group};

#[test]
fn dm_plaintext_quote_is_one_line_unicode_limited_and_keeps_reply_body() {
    let quoted = behavior::quoted_dm_text("Maya\nChen", &"Ж".repeat(100), "  reply\nmore");
    let (quote, body) = behavior::split_dm_quote(&quoted).unwrap();
    assert_eq!(quote, format!("Maya Chen: {}", "Ж".repeat(80)));
    assert_eq!(body, "  reply\nmore");
    assert!(behavior::split_dm_quote("ordinary\ntext").is_none());
}

#[test]
fn same_author_continues_only_with_nonnegative_gap_below_five_minutes() {
    for (gap, start) in [
        (0, false),
        (299_999, false),
        (300_000, true),
        (300_001, true),
        (-1, true),
    ] {
        assert_eq!(
            starts_group("alice", "alice", 1_000_000, 1_000_000 + gap, true, false),
            start,
            "gap {gap}"
        );
    }
}

#[test]
fn changing_author_day_or_reply_starts_a_group() {
    assert!(starts_group("alice", "bob", 1_000, 1_000, true, false));
    assert!(starts_group("alice", "alice", 1_000, 2_000, false, false));
    assert!(starts_group("alice", "alice", 1_000, 2_000, true, true));
}

#[test]
fn overflowing_timestamp_gap_cannot_join_a_group() {
    assert!(starts_group(
        "alice",
        "alice",
        i64::MIN,
        i64::MAX,
        true,
        false
    ));
}

#[test]
fn copying_without_selection_preserves_original_text_and_whitespace() {
    let original = "  **Привет** 👩🏽‍💻\nhttps://example.org/путь?q=1\n\t";
    assert_eq!(copy_text(original, ""), original);
    assert_eq!(copy_text("", ""), "");
}

#[test]
fn selected_unicode_is_copied_verbatim_without_surrounding_text() {
    let original = "Автор: Привет 👩🏽‍💻 cafe\u{301} 世界\nконец";
    assert_eq!(
        copy_text(original, "👩🏽‍💻 cafe\u{301} 世界"),
        "👩🏽‍💻 cafe\u{301} 世界"
    );
    assert_eq!(copy_text(original, "\n"), "\n");
    assert_eq!(copy_text(original, " "), " ");
}

#[test]
fn own_channel_message_exposes_supported_mutations_and_copy() {
    let a = message_actions(true, false, true, true);
    assert!(a.copy_text && a.copy_selected && a.reply && a.react && a.edit && a.delete);
}

#[test]
fn other_channel_authors_never_grant_edit_or_delete() {
    let a = message_actions(false, false, false, true);
    assert!(a.copy_text && a.reply && a.react);
    assert!(!a.copy_selected && !a.edit && !a.delete);
}

#[test]
fn dm_menu_exposes_local_reply_but_no_protocol_mutations_for_either_author() {
    for own in [false, true] {
        for selected in [false, true] {
            let a = message_actions(own, true, selected, true);
            assert!(a.copy_text);
            assert_eq!(a.copy_selected, selected);
            assert!(a.reply && !a.react && !a.edit && !a.delete);
        }
    }
}

#[test]
fn disabled_actions_keep_copy_available_and_hide_mutations() {
    for dm in [false, true] {
        for own in [false, true] {
            let a = message_actions(own, dm, true, false);
            assert!(a.copy_text && a.copy_selected);
            assert!(!a.reply && !a.react && !a.edit && !a.delete);
        }
    }
}
