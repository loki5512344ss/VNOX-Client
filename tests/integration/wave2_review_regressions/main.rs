//! Standalone source contracts; run with rustc --edition=2024 --test.
//! These inspect wiring only. Native focus and X11 clipboard require runtime checks.
const SETTINGS: &str =
    include_str!("../../../src/ui/slint/dialogs/server/server-settings-dialog.slint");
const PERSON: &str = include_str!("../../../src/ui/slint/home/dialogs/person-card.slint");
const BINDINGS: &str = include_str!("../../../src/ui/dialogs/server/channels/bindings.rs");
const MENU: &str = include_str!("../../../src/ui/dialogs/server/channels/menu.rs");

fn compact(source: &str) -> String {
    source.split_whitespace().collect()
}

fn block(source: &str, open: usize) -> &str {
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
    panic!("unbalanced source block");
}

fn webhook_action(source: &str) -> Option<(usize, &str)> {
    source
        .match_indices("ActionButton{")
        .find_map(|(start, marker)| {
            let body = block(source, start + marker.len() - 1);
            body.contains("ChatState.open-webhooks()")
                .then_some((start, body))
        })
}

#[test]
fn server_settings_omits_duplicate_webhooks_entry() {
    let source = compact(SETTINGS);
    assert!(
        webhook_action(&source).is_none(),
        "remove duplicate node-settings Webhooks; retain the scoped channel-menu entry"
    );
}

#[test]
fn server_settings_webhooks_entry_uses_supported_webhook_icon() {
    let source = compact(SETTINGS);
    if let Some((_, action)) = webhook_action(&source) {
        assert!(
            action.contains("icon:\"webhook\""),
            "Webhooks must use the supported webhook symbol"
        );
    }
}

#[test]
fn removed_server_settings_fallback_leaves_no_dead_callback_or_wiring() {
    let state = include_str!("../../../src/ui/slint/chat/chat-state.slint");
    let shell = include_str!("../../../src/app/bindings/shell.rs");
    let bindings = include_str!("../../../src/app/bindings/mod.rs");
    assert!(
        !state.contains("callback open-webhooks("),
        "remove the callback used only by the duplicate fallback"
    );
    assert!(
        !shell.contains(".on_open_webhooks("),
        "remove the duplicate fallback handler"
    );
    assert!(
        !bindings.contains("shell::webhooks("),
        "remove registration of the unused handler"
    );
}

#[test]
fn channel_menu_retains_integrations_for_nonempty_community_text_scope() {
    let source = compact(MENU);
    let action = "add(\"Integrations\",\"webhook\",\"integrations\")";
    let start = source
        .find(action)
        .expect("retain Integrations with supported webhook icon");
    let guard = source[..start]
        .rfind("if!server")
        .expect("channel-only scope guard");
    let condition = &source[guard..start];
    for required in [
        "channel.id==context",
        "channel.kind==\"text\"",
        "channel.guild_id.as_ref().is_some_and(|id|!id.is_empty())",
        "channel.guild_id==ui.active_guild_id",
    ] {
        assert!(
            condition.contains(required),
            "preserve Integrations scope guard: {required}"
        );
    }
    assert!(
        !condition.contains("allowed(ui)"),
        "valid community scope must not require node-admin capability"
    );
}

#[test]
fn person_card_escape_clears_profile_and_consumes_the_key() {
    let source = compact(PERSON);
    let handled = source.match_indices("Key.Escape").any(|(start, _)| {
        let Some(relative) = source[start..].find('{') else {
            return false;
        };
        let body = block(&source, start + relative);
        body.contains("HomeState.profile-id=\"\"") && body.contains("returnaccept")
    });
    assert!(
        handled,
        "PersonCard must close its profile on Escape and consume the event"
    );
}

#[test]
fn person_card_takes_native_focus_when_opened() {
    let source = compact(PERSON);
    assert!(
        source.contains("FocusScope{"),
        "profile needs a native keyboard focus scope"
    );
    assert!(
        source.contains("init=>{") && source.contains(".focus()"),
        "opening profile must transfer focus from the composer"
    );
}

#[test]
fn copy_node_address_retains_clipboard_owner_outside_callback() {
    let source = compact(BINDINGS);
    let start = source
        .find(".on_management_menu_chosen(move|")
        .expect("management callback");
    let open = start + source[start..].find('{').unwrap();
    let callback = block(&source, open);
    let copy_start = callback
        .find("\"copy-address\"=>{")
        .expect("copy address action");
    let copy_open = copy_start + callback[copy_start..].find('{').unwrap();
    let copy = block(callback, copy_open);
    assert!(
        !copy.contains(".and_then(|mutclipboard|clipboard.set_text"),
        "transient Clipboard loses ownership after set_text returns"
    );
    // Accept the existing Home RefCell<Option<Clipboard>> strategy, Rc-wrapped
    // slots, or a Clipboard itself moved into the retained callback closure.
    let retained = source[..start].split(';').any(|statement| {
        let Some(binding) = statement.rsplit("let").next() else {
            return false;
        };
        let Some((name, initializer)) = binding.split_once('=') else {
            return false;
        };
        let name = name
            .strip_prefix("mut")
            .unwrap_or(name)
            .split(':')
            .next()
            .unwrap();
        !name.is_empty()
            && name
                .chars()
                .all(|ch| ch.is_ascii_alphanumeric() || ch == '_')
            && initializer.contains("Clipboard")
            && (copy.contains(&format!("{name}.borrow_mut()"))
                || copy.contains(&format!("{name}.set_text(")))
    });
    assert!(
        retained,
        "copy address must use a Clipboard owner defined outside and captured by the callback"
    );
}
