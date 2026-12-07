//! Shared message policies used by model projection and native UI callbacks.
pub fn starts_group(
    previous_author: &str,
    author: &str,
    previous_ms: i64,
    current_ms: i64,
    same_day: bool,
    is_reply: bool,
) -> bool {
    previous_author != author
        || !same_day
        || is_reply
        || !current_ms
            .checked_sub(previous_ms)
            .is_some_and(|gap| (0..300_000).contains(&gap))
}

/// Return exactly the selected Unicode text, or the original when nothing is selected.
pub fn copy_text(original: &str, selected: &str) -> String {
    if selected.is_empty() {
        original
    } else {
        selected
    }
    .to_owned()
}

/// Capabilities currently supported by the message's transport and bindings.
pub struct MessageActions {
    pub copy_text: bool,
    pub copy_selected: bool,
    pub reply: bool,
    pub react: bool,
    pub edit: bool,
    pub delete: bool,
}

pub fn message_actions(
    is_own: bool,
    is_dm: bool,
    has_selection: bool,
    actions_enabled: bool,
) -> MessageActions {
    let channel = actions_enabled && !is_dm;
    MessageActions {
        copy_text: true,
        copy_selected: has_selection,
        reply: actions_enabled,
        react: channel,
        edit: channel && is_own,
        delete: channel && is_own,
    }
}

/// Quote plaintext before encryption; snippets never introduce additional lines.
pub fn quoted_dm_text(sender: &str, original: &str, body: &str) -> String {
    let sender: String = sender
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(80)
        .collect();
    let excerpt: String = original
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(80)
        .collect();
    format!("> {sender}: {excerpt}\n{body}")
}

/// Recognize only the local first-line quote convention, without changing payloads.
pub fn split_dm_quote(content: &str) -> Option<(&str, &str)> {
    let (line, body) = content.split_once('\n')?;
    let quote = line.strip_prefix("> ")?;
    let (sender, _) = quote.split_once(": ")?;
    (!sender.trim().is_empty()).then_some((quote, body))
}
