//! Source contracts for finish plan steps 7–10; missing handlers fail assertions,
//! without depending on not-yet-generated Slint methods. Runtime remains separate.
const MAIN: &str = include_str!("../../../src/ui/slint/app/main-window.slint");
const CHAT: &str = include_str!("../../../src/ui/slint/chat/chat-panel.slint");
const PICKER: &str = include_str!("../../../src/ui/slint/chat/composer/emoji-picker.slint");
const FORUM: &str = include_str!("../../../src/ui/slint/forum/forum-panel.slint");

fn compact(source: &str) -> String {
    source.split_whitespace().collect()
}

fn body_at(source: &str, open: usize) -> &str {
    let mut depth = 1;
    let mut quoted = false;
    let mut escaped = false;
    for (offset, ch) in source[open + 1..].char_indices() {
        if !quoted {
            match ch {
                '{' => depth += 1,
                '}' => depth -= 1,
                _ => {}
            }
        }
        if ch == '"' && !escaped {
            quoted = !quoted;
        }
        escaped = ch == '\\' && !escaped;
        if depth == 0 {
            return &source[open + 1..open + 1 + offset];
        }
    }
    panic!("unbalanced Slint block");
}

fn key_handlers(source: &str) -> String {
    let source = compact(source);
    source
        .match_indices("key-pressed(event)=>{")
        .map(|(start, marker)| body_at(&source, start + marker.len() - 1))
        .collect::<Vec<_>>()
        .join("\n")
}

fn branch<'a>(handlers: &'a str, key: &str) -> (&'a str, &'a str) {
    for (start, _) in handlers.match_indices("if") {
        if start > 0
            && handlers.as_bytes()[start - 1].is_ascii_alphanumeric()
            && !handlers[..start].ends_with("}else")
        {
            continue;
        }
        let Some(offset) = handlers[start..].find('{') else {
            continue;
        };
        let open = start + offset;
        let condition = &handlers[start + 2..open];
        if condition.contains(key) {
            return (condition, body_at(handlers, open));
        }
    }
    panic!("missing key handler for {key}");
}

#[test]
fn f6_dispatches_forward_and_shift_backward_to_focus_regions() {
    let handlers = key_handlers(MAIN);
    let (_, body) = branch(&handlers, "Key.F6");
    assert!(
        body.contains("event.modifiers.shift"),
        "Shift+F6 reverses direction"
    );
    assert!(
        body.contains("focus"),
        "F6 must dispatch region focus, not just consume the key"
    );
    assert!(
        body.contains("returnaccept"),
        "region navigation consumes F6 once"
    );
    // Consumers may use forward-focus, a focus function or a state observer;
    // no particular Rust/Slint focus callback name is prescribed here.
    for (name, source) in [
        (
            "rail",
            include_str!("../../../src/ui/slint/nav/rail/server-rail.slint"),
        ),
        (
            "sidebar",
            include_str!("../../../src/ui/slint/nav/sidebar/sidebar.slint"),
        ),
        ("chat", CHAT),
        (
            "members",
            include_str!("../../../src/ui/slint/chat/details/members-panel.slint"),
        ),
        ("forum", FORUM),
    ] {
        let source = compact(source);
        assert!(
            source.contains("forward-focus:")
                || (source.contains("changed") && source.contains(".focus()"))
                || (source.contains("functionfocus") && source.contains(".focus()")),
            "{name} must transfer native focus into its region"
        );
    }
}

#[test]
fn chat_page_keys_and_ctrl_end_reach_the_existing_message_flickable() {
    let handlers = key_handlers(CHAT);
    let (up_condition, up) = branch(&handlers, "Key.PageUp");
    let (down_condition, down) = branch(&handlers, "Key.PageDown");
    let (end_condition, end) = branch(&handlers, "Key.End");
    assert!(up_condition.contains("event.text") && down_condition.contains("event.text"));
    assert!(
        end_condition.contains("event.modifiers.control"),
        "plain End stays editor navigation"
    );
    let source = compact(CHAT);
    let flickable = source
        .split_once(":=Flickable{")
        .expect("message history needs an addressable Flickable")
        .0;
    let target = flickable
        .rsplit(|ch: char| !ch.is_ascii_alphanumeric() && ch != '-' && ch != '_')
        .next()
        .expect("Flickable identifier");
    assert!(!target.is_empty());
    for (key, action) in [("PageUp", up), ("PageDown", down), ("Ctrl+End", end)] {
        assert!(action.contains("returnaccept"), "{key} must consume paging");
        let mut reachable = action.to_string();
        // Follow local Slint functions without fixing their names in the contract.
        for call in action.split("root.").skip(1) {
            let function = call.split('(').next().unwrap();
            let marker = format!("function{function}(");
            if let Some(start) = source.find(&marker) {
                let open = start + source[start..].find('{').unwrap();
                reachable.push_str(body_at(&source, open));
            }
        }
        assert!(
            reachable.contains(&format!("{target}.content-y=")),
            "{key} must change real history viewport"
        );
        assert!(
            reachable.contains(&format!("{target}.height"))
                && reachable.contains(&format!("{target}.content-height")),
            "{key} must respect scroll bounds"
        );
    }
    assert_ne!(up, down, "PageUp and PageDown must not route identically");
}

#[test]
fn reaction_numbers_one_through_eight_choose_visible_glyphs_only_in_reaction_mode() {
    let handlers = key_handlers(PICKER);
    let (condition, reactions) = branch(&handlers, "root.reaction-mode");
    assert!(
        condition.contains("!event.modifiers.control")
            && condition.contains("!event.modifiers.alt")
    );
    for digit in 1..=8 {
        let (condition, action) = branch(reactions, &format!("event.text==\"{digit}\""));
        assert!(
            condition.contains(&format!("EmojiCatalog.shown.length>{}", digit - 1)),
            "digit {digit} must check visible result bounds"
        );
        assert!(
            action.contains(&format!(
                "root.picked(EmojiCatalog.shown[{}].glyph)",
                digit - 1
            )),
            "digit {digit} chooses displayed result, not catalogue position"
        );
        assert!(action.contains("returnaccept"));
    }
    let row = compact(include_str!(
        "../../../src/ui/slint/chat/messages/message-row.slint"
    ));
    assert!(
        row.contains("reaction-mode:true;"),
        "message reaction popup must enable numeric mode"
    );
}

#[test]
fn shift_enter_inserts_composer_emoji_without_closing_picker() {
    let handlers = key_handlers(PICKER);
    let (_, enter) = branch(&handlers, "event.text==\"\\n\"");
    let (condition, keep_open) = branch(enter, "event.modifiers.shift");
    assert!(
        condition.contains("!root.reaction-mode"),
        "keep-open belongs to composer picker"
    );
    assert!(keep_open.contains("root.picked-keep-open(EmojiCatalog.shown[root.selected].glyph)"));
    let source = compact(CHAT);
    let start = source
        .find("picked-keep-open(glyph)=>{")
        .expect("composer must consume keep-open insertion");
    let open = start + source[start..].find('{').unwrap();
    let insertion = body_at(&source, open);
    assert!(insertion.contains("glyph") && insertion.contains("ChatState.input-edited("));
    assert!(
        !insertion.contains(".close()"),
        "Shift+Enter must preserve popup"
    );
    assert!(
        enter.contains("root.picked(EmojiCatalog.shown[root.selected].glyph)"),
        "plain Enter still commits selected emoji"
    );
}

#[test]
fn forum_ctrl_enter_routes_topic_and_reply_with_context_and_busy_guards() {
    let handlers = key_handlers(FORUM);
    let (condition, submit) = branch(&handlers, "event.text==\"\\n\"");
    assert!(
        condition.contains("event.modifiers.control"),
        "plain Enter must not submit forum forms"
    );
    let guarded = format!("{condition}{{{submit}}}");
    assert!(
        guarded.contains("!ChatState.forum-busy"),
        "busy forms cannot submit again"
    );
    assert!(
        guarded.contains("ChatState.forum-supported"),
        "unsupported forum cannot submit"
    );
    let (topic_condition, topic) = branch(submit, "ChatState.forum-creating");
    assert!(!topic_condition.contains("!ChatState.forum-creating"));
    assert!(topic.contains("ChatState.forum-submit-topic()"));
    let (reply_condition, reply) = branch(submit, "ChatState.forum-topic-open");
    assert!(!reply_condition.contains("!ChatState.forum-topic-open"));
    assert!(reply.contains("ChatState.forum-submit-reply()"));
    assert!(submit.contains("returnaccept"));
}
