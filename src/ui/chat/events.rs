use crate::ui::home::olm::canonical_account;
use crate::ui::state::{ChatMessage, UiState};
use std::collections::HashMap;
use vnox_client::net::NetHandle;
use vnox_client::proto::types::{ChatMsg, NetCommand, NetEvent};
/// Reaction click: removes the local user's reaction when it is already set, adds it otherwise.
pub(crate) fn reaction_command(
    ui: &UiState,
    own_user_id: &str,
    channel_id: String,
    message_id: String,
    emoji: String,
) -> NetCommand {
    let already = ui
        .messages
        .get(&channel_id)
        .and_then(|messages| messages.iter().find(|m| m.message_id == message_id))
        .and_then(|m| m.reactions.get(&emoji))
        .is_some_and(|users| users.iter().any(|u| u == own_user_id));
    if already {
        NetCommand::ReactionRemove {
            channel_id,
            message_id,
            emoji,
        }
    } else {
        NetCommand::ReactionAdd {
            channel_id,
            message_id,
            emoji,
        }
    }
}

pub(in crate::ui) fn into_msg(m: ChatMsg) -> ChatMessage {
    ChatMessage {
        message_id: m.message_id,
        sender_id: m.sender_id,
        content: m.content,
        timestamp: m.timestamp,
        edited: false,
        reactions: HashMap::new(),
        reply_to: m.reply_to,
    }
}

pub(in crate::ui) fn parse_hex_color(hex: &str) -> Option<String> {
    let hex = hex.trim_start_matches('#');
    if hex.len() != 6 {
        return None;
    }
    u32::from_str_radix(hex, 16).ok()?;
    Some(hex.to_string())
}
pub(in crate::ui) fn handle(ui: &mut UiState, _net: &NetHandle, event: NetEvent) {
    match event {
        NetEvent::ProfileUpdated(profile) => {
            ui.apply_member_profile(profile);
        }
        NetEvent::DmStart {
            dm_id,
            other_account_id,
            other_nickname,
            messages,
            unread_count,
            ..
        } => {
            // Legacy history stays under its original, unencrypted conversation.
            // The immutable gateway AUTH→account mapping opens a separate Olm view.
            if canonical_account(&other_account_id) {
                let id = format!("olm:{other_account_id}");
                if let Some(conversation) = ui
                    .dm_conversations
                    .iter_mut()
                    .find(|conversation| conversation.dm_id == id)
                {
                    conversation.other_nickname = other_nickname;
                } else {
                    ui.dm_conversations.push(crate::ui::state::DmConversation {
                        dm_id: id.clone(),
                        other_account_id,
                        other_nickname,
                        unread_count: 0,
                        e2ee_enabled: ui.olm_ready.is_some(),
                        pending_message: None,
                    });
                }
                ui.select_dm(id);
                return;
            }
            if !ui.dm_conversations.iter().any(|c| c.dm_id == dm_id) {
                ui.dm_conversations.push(crate::ui::state::DmConversation {
                    dm_id: dm_id.clone(),
                    other_nickname,
                    unread_count,
                    e2ee_enabled: false,
                    other_account_id: String::new(),
                    pending_message: None,
                });
            }
            ui.dm_messages
                .insert(dm_id.clone(), messages.into_iter().map(into_msg).collect());
            ui.select_dm(dm_id);
        }
        NetEvent::ChatMessage {
            message_id,
            channel_id,
            sender_id,
            content,
            timestamp,
            reply_to,
            ..
        } => {
            ui.messages
                .entry(channel_id)
                .or_default()
                .push(ChatMessage {
                    message_id,
                    sender_id,
                    content,
                    timestamp,
                    edited: false,
                    reactions: HashMap::new(),
                    reply_to,
                });
            ui.scroll_bottom = true;
        }
        NetEvent::ChatHistory {
            channel_id,
            messages,
        } => {
            ui.messages
                .insert(channel_id, messages.into_iter().map(into_msg).collect());
            ui.scroll_bottom = true;
        }
        NetEvent::ProfileWarning {
            message,
            rejected_join,
        } => {
            // A failed background refresh still sends the valid queued join using the
            // last verified profile. Cancel only a join this warning explicitly rejected.
            if rejected_join
                .as_deref()
                .is_some_and(|channel| ui.pending_voice_join.as_deref() == Some(channel))
            {
                ui.cancel_pending_voice_join();
            }
            ui.status_msg = Some(crate::ui::i18n::text(&message).into());
        }
        NetEvent::Error { message, .. } => {
            ui.cancel_pending_voice_join();
            if message.starts_with("media:") {
                crate::ui::voice::share::on_error(&message);
            }
            ui.status_msg = Some(crate::ui::i18n::Message::with(
                "Server error: {message}",
                vec![("message", message.to_string())],
            ));
        }
        NetEvent::ReactionAdded {
            channel_id,
            message_id,
            user_id,
            emoji,
        } => {
            if let Some(msgs) = ui.messages.get_mut(&channel_id)
                && let Some(msg) = msgs.iter_mut().find(|m| m.message_id == message_id)
            {
                msg.reactions.entry(emoji).or_default().push(user_id);
            }
        }
        NetEvent::ReactionRemoved {
            channel_id,
            message_id,
            user_id,
            emoji,
        } => {
            if let Some(msgs) = ui.messages.get_mut(&channel_id)
                && let Some(msg) = msgs.iter_mut().find(|m| m.message_id == message_id)
                && let Some(users) = msg.reactions.get_mut(&emoji)
            {
                users.retain(|u| u != &user_id);
                if users.is_empty() {
                    msg.reactions.remove(&emoji);
                }
            }
        }
        NetEvent::MessageEdited {
            channel_id,
            message_id,
            content,
            ..
        } => {
            if let Some(msgs) = ui.messages.get_mut(&channel_id)
                && let Some(msg) = msgs.iter_mut().find(|m| m.message_id == message_id)
            {
                msg.content = content;
                msg.edited = true;
            }
        }
        NetEvent::MessageDeleted {
            channel_id,
            message_id,
        } => {
            if let Some(msgs) = ui.messages.get_mut(&channel_id) {
                msgs.retain(|m| m.message_id != message_id);
            }
        }
        NetEvent::DmMessage {
            dm_id,
            sender_id,
            content,
            timestamp,
            ..
        } => {
            ui.dm_messages
                .entry(dm_id.clone())
                .or_default()
                .push(ChatMessage {
                    message_id: uuid::Uuid::new_v4().to_string(),
                    sender_id,
                    content,
                    timestamp,
                    edited: false,
                    reactions: HashMap::new(),
                    reply_to: None,
                });
            if ui.active_dm_id.as_deref() != Some(&dm_id)
                && let Some(c) = ui.dm_conversations.iter_mut().find(|c| c.dm_id == dm_id)
            {
                c.unread_count += 1;
            }
        }
        NetEvent::DmHistory { dm_id, messages } => {
            ui.dm_messages
                .insert(dm_id, messages.into_iter().map(into_msg).collect());
        }
        NetEvent::ReadReceiptBroadcast {
            channel_id,
            user_id,
            last_read_message_id,
        } => {
            ui.read_receipts
                .entry(channel_id)
                .or_default()
                .insert(user_id, last_read_message_id);
        }
        NetEvent::UserColor { user_id, color } => {
            if let Some(c) = parse_hex_color(&color) {
                ui.user_colors.insert(user_id, c);
            }
        }
        _ => {}
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/ui/update/reaction_tests/tests.rs"]
mod reaction_tests;
