//! Preview-local adapters for the real message policies; no service or browser access.
use slint::{ComponentHandle, Model};

#[allow(dead_code)]
#[path = "../../../src/ui/chat/behavior.rs"]
mod behavior;
#[path = "home.rs"]
mod home;

pub fn reply_plaintext(
    window: &crate::MainWindow,
    text: slint::SharedString,
) -> slint::SharedString {
    let chat = window.global::<crate::generated::ChatState>();
    if chat.get_is_dm() && !chat.get_replying_to_message().is_empty() {
        behavior::quoted_dm_text(
            &chat.get_replying_to_sender(),
            &chat.get_replying_to_content(),
            &text,
        )
        .into()
    } else {
        text
    }
}

pub fn bind(window: &crate::MainWindow) {
    home::bind(window);
    let chat = window.global::<crate::generated::ChatState>();
    let weak = window.as_weak();
    chat.on_edit_msg(move |id| {
        let Some(window) = weak.upgrade() else { return };
        let chat = window.global::<crate::generated::ChatState>();
        if !chat.get_is_dm()
            && let Some(message) = chat
                .get_messages()
                .iter()
                .find(|m| m.message_id == id && m.is_own)
        {
            chat.set_input_text(message.content);
            chat.set_editing(true);
        }
    });
    let weak = window.as_weak();
    chat.on_cancel_edit(move || {
        if let Some(window) = weak.upgrade() {
            window
                .global::<crate::generated::ChatState>()
                .set_editing(false);
            window
                .global::<crate::generated::ChatState>()
                .set_input_text("".into());
        }
    });
    let weak = window.as_weak();
    window
        .global::<crate::generated::SettingsState>()
        .on_text_size_changed(move |value| {
            if let Some(window) = weak.upgrade() {
                window
                    .global::<crate::generated::SettingsState>()
                    .set_text_size(value);
            }
        });
    chat.on_dm_quote(|content| {
        behavior::split_dm_quote(&content)
            .map_or("", |(quote, _)| quote)
            .into()
    });
    chat.on_dm_body(|content| {
        behavior::split_dm_quote(&content)
            .map_or(content.as_str(), |(_, body)| body)
            .into()
    });
    chat.on_message_menu_actions(|actions| {
        crate::model(
            actions
                .iter()
                .filter(|action| !action.text.is_empty())
                .collect(),
        )
    });
    chat.on_message_actions(|own, dm, selected, enabled| {
        // Display the real policy; unbound mutation callbacks remain offline no-ops.
        let actions = behavior::message_actions(own, dm, selected, enabled);
        crate::generated::MessageActions {
            copy_text: actions.copy_text,
            copy_selected: actions.copy_selected,
            reply: actions.reply,
            react: actions.react,
            edit: actions.edit,
            delete: actions.delete,
        }
    });
    chat.on_message_copy_text(|original, anchor, cursor| {
        let start = usize::try_from(anchor.min(cursor)).unwrap_or_default();
        let end = usize::try_from(anchor.max(cursor)).unwrap_or_default();
        behavior::copy_text(&original, original.get(start..end).unwrap_or_default()).into()
    });
    chat.on_open_message_link(|uri| {
        println!("preview link requested (browser suppressed): {uri}");
    });
    let weak = window.as_weak();
    window
        .global::<crate::generated::SettingsState>()
        .on_theme_selected(move |mode| {
            if let Some(window) = weak.upgrade() {
                println!("preview theme choice (not persisted): {mode}");
                window
                    .global::<crate::generated::SettingsState>()
                    .set_theme_mode(mode);
            }
        });
}
