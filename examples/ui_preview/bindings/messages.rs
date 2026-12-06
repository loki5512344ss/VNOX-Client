//! Preview-local adapters for the real message policies; no service or browser access.
use slint::{ComponentHandle, Model};

#[allow(dead_code)]
#[path = "../../../src/ui/chat/behavior.rs"]
mod behavior;

pub fn bind(window: &crate::MainWindow) {
    let chat = window.global::<crate::generated::ChatState>();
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
