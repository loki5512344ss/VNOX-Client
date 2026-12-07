//! Local message tools shared by the application and offline preview.
use super::local_types::{ChatState, MainWindow, MessageItem};
use slint::{ComponentHandle, Model, VecModel};
use std::rc::Rc;

/// Bookmarks are session-local snapshots; no unsupported network operation is sent.
pub fn wire(window: &MainWindow, current_draft: impl Fn() -> slint::SharedString + 'static) {
    let weak = window.as_weak();
    window
        .global::<ChatState>()
        .on_local_message_action(move |action, message| {
            let Some(window) = weak.upgrade() else { return };
            let chat = window.global::<ChatState>();
            match action.as_str() {
                "bookmark" => {
                    let mut saved: Vec<MessageItem> = chat.get_saved_messages().iter().collect();
                    if let Some(index) = saved
                        .iter()
                        .position(|item| item.message_id == message.message_id)
                    {
                        saved.remove(index);
                        chat.set_local_message_status("bookmark-removed".into());
                    } else {
                        saved.push(message);
                        chat.set_local_message_status("bookmarked".into());
                    }
                    chat.set_saved_messages(Rc::new(VecModel::from(saved)).into());
                }
                "unread" => {
                    if chat.get_unread_message_id() == message.message_id {
                        chat.set_unread_message_id("".into());
                        chat.set_local_message_status("unread-cleared".into());
                    } else {
                        chat.set_unread_message_id(message.message_id);
                        chat.set_local_message_status("unread".into());
                    }
                }
                "forward" => {
                    // This is an ordinary message draft; the existing send callback handles
                    // channel transport and DM encryption after the user reviews and sends it.
                    let previous_draft = current_draft();
                    chat.invoke_cancel_edit();
                    chat.set_editing(false);
                    chat.invoke_cancel_reply();
                    let body = if message.media_source.is_empty() {
                        &message.content
                    } else {
                        &message.media_source
                    };
                    let draft = format!("{}\n> {}: {}", previous_draft, message.sender_name, body);
                    chat.set_input_text(draft.as_str().into());
                    chat.invoke_input_edited(draft.into());
                    chat.set_local_message_status("forward".into());
                }
                _ => {}
            }
        });
}

#[cfg(test)]
#[path = "../../../../tests/task15/local_tools.rs"]
mod tests;
