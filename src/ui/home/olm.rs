pub(crate) use super::send::queue_olm_send;
pub(in crate::ui) use super::send::scope::{begin_olm_scope, reset_olm_connection};
pub(crate) use super::send::validation::olm_send_command;
use crate::ui::state::{ChatMessage, ConnState, UiState};
use std::collections::HashMap;
#[cfg(test)]
use vnox_client::proto::types::NetCommand;
use vnox_client::proto::types::NetEvent;
pub(in crate::ui) fn canonical_account(value: &str) -> bool {
    uuid::Uuid::parse_str(value).is_ok_and(|id| !id.is_nil() && id.to_string() == value)
}

pub(in crate::ui) fn cache_olm_drafts(ui: &mut UiState) {
    let Some((gateway, auth)) = ui.olm_scope.clone() else {
        return;
    };
    if let Some(id) = &ui.active_dm_id {
        let key = format!("dm:{id}");
        if ui.chat_input.is_empty() {
            ui.drafts.remove(&key);
        } else {
            ui.drafts.insert(key, ui.chat_input.clone());
        }
    }
    for conversation in &ui.dm_conversations {
        let account = &conversation.other_account_id;
        if !canonical_account(account) {
            continue;
        }
        let scope = (gateway.clone(), auth.clone(), account.clone());
        match ui.drafts.get(&format!("dm:{}", conversation.dm_id)) {
            Some(text) if !text.is_empty() => {
                ui.olm_saved_drafts.insert(scope, text.clone());
            }
            _ => {
                ui.olm_saved_drafts.remove(&scope);
            }
        }
    }
}

pub(in crate::ui) fn restore_olm_drafts(ui: &mut UiState) {
    let Some((gateway, auth)) = &ui.olm_scope else {
        return;
    };
    for ((saved_gateway, saved_auth, account), text) in &ui.olm_saved_drafts {
        if saved_gateway != gateway || saved_auth != auth {
            continue;
        }
        let id = format!("olm:{account}");
        if !ui
            .dm_conversations
            .iter()
            .any(|conversation| conversation.dm_id == id)
        {
            ui.dm_conversations.push(crate::ui::state::DmConversation {
                dm_id: id.clone(),
                other_account_id: account.clone(),
                other_nickname: super::display::names::account_name(ui, account),
                unread_count: 0,
                e2ee_enabled: true,
                pending_message: None,
            });
        }
        ui.drafts
            .entry(format!("dm:{id}"))
            .or_insert_with(|| text.clone());
        if ui.active_dm_id.is_none() && ui.active_channel.is_none() {
            ui.active_dm_id = Some(id);
            ui.chat_input = text.clone();
        }
    }
}

pub(in crate::ui) fn process_olm_event(ui: &mut UiState, event: &NetEvent) {
    let (NetEvent::OlmSendFailed { session_id, .. }
    | NetEvent::OlmSendState { session_id, .. }
    | NetEvent::OlmIdentityChanged { session_id, .. }
    | NetEvent::OlmTrustResult { session_id, .. }
    | NetEvent::OlmReady { session_id, .. }
    | NetEvent::OlmUnavailable { session_id }
    | NetEvent::OlmMessage { session_id, .. }
    | NetEvent::OlmWarning { session_id, .. }
    | NetEvent::OlmSendRejected { session_id, .. }) = event
    else {
        return;
    };
    if !matches!(&ui.conn, ConnState::Connected { session_id:current, .. } if current == session_id)
    {
        return;
    }
    match event {
        NetEvent::OlmSendFailed {
            recipient_account_id,
            message_id,
            reason,
            ..
        } => {
            if let Some(pending) = ui.olm_outbox.get_mut(message_id)
                && pending.conversation_id == format!("olm:{recipient_account_id}")
                && pending.state != crate::ui::state::dm::DmDelivery::Sent
            {
                pending.state =
                    crate::ui::state::dm::DmDelivery::Failed(super::send::failure_text(reason));
            }
        }
        NetEvent::OlmSendState {
            recipient_account_id,
            message_id,
            state,
            ..
        } => {
            if let Some(pending) = ui.olm_outbox.get_mut(message_id)
                && pending.conversation_id == format!("olm:{recipient_account_id}")
                && pending.state != crate::ui::state::dm::DmDelivery::Sent
            {
                pending.state =
                    if matches!(state, vnox_client::proto::types::OlmDeliveryState::Sent) {
                        crate::ui::state::dm::DmDelivery::Sent
                    } else {
                        crate::ui::state::dm::DmDelivery::Sending
                    };
            }
        }
        NetEvent::OlmIdentityChanged {
            expected,
            replacement,
            ..
        } => {
            ui.olm_key_changes.insert(
                format!("{}:{}", replacement.account_id, replacement.device_id),
                (expected.clone(), replacement.clone()),
            );
        }
        NetEvent::OlmTrustResult {
            device, accepted, ..
        } => {
            let key = format!("{}:{}", device.account_id, device.device_id);
            if *accepted
                && ui
                    .olm_key_changes
                    .get(&key)
                    .is_some_and(|(_, replacement)| replacement == device)
            {
                ui.olm_key_changes.remove(&key);
                ui.dm_error = None;
            } else if !accepted {
                ui.dm_error = Some("The new key could not be trusted. Unconfirmed encrypted messages must be resolved first.".into());
            }
        }
        NetEvent::OlmReady { account_id, .. } if canonical_account(account_id) => {
            ui.olm_ready = Some((session_id.clone(), account_id.clone()));
            if ui.dm_error.as_deref()
                == Some("Encrypted messaging is not ready. Your draft has been kept.")
            {
                ui.dm_error = None;
            }
            restore_olm_drafts(ui);
            for conversation in &mut ui.dm_conversations {
                conversation.e2ee_enabled = canonical_account(&conversation.other_account_id);
            }
        }
        NetEvent::OlmUnavailable { .. } => {
            ui.olm_ready = None;
            ui.dm_error.get_or_insert_with(|| {
                "Encrypted messaging is not ready. Your draft has been kept.".into()
            });
            for conversation in &mut ui.dm_conversations {
                conversation.e2ee_enabled = false;
                conversation.pending_message = None;
            }
        }
        NetEvent::OlmWarning { message, .. } => {
            tracing::warn!(warning = %message, "Olm maintenance warning");
        }
        NetEvent::OlmSendRejected { message_id, .. } => {
            if let Some(pending) = ui.olm_outbox.get_mut(message_id)
                && pending.state == crate::ui::state::dm::DmDelivery::Sending
            {
                pending.state = crate::ui::state::dm::DmDelivery::Failed(
                    "The node rejected this encrypted message.".into(),
                );
            }
            for conversation in &mut ui.dm_conversations {
                if conversation
                    .pending_message
                    .as_ref()
                    .is_some_and(|(id, _)| id == message_id)
                {
                    conversation.pending_message = None;
                }
            }
        }
        NetEvent::OlmMessage { message, .. } => {
            let Some((ready, own)) = &ui.olm_ready else {
                return;
            };
            if ready != session_id {
                return;
            }
            let outgoing = &message.sender_account_id == own;
            if !outgoing && &message.recipient_account_id != own {
                return;
            }
            let account = if outgoing {
                &message.recipient_account_id
            } else {
                &message.sender_account_id
            };
            if !canonical_account(account) {
                return;
            }
            let id = format!("olm:{account}");
            if !ui
                .dm_conversations
                .iter()
                .any(|conversation| conversation.dm_id == id)
            {
                ui.dm_conversations.push(crate::ui::state::DmConversation {
                    dm_id: id.clone(),
                    other_account_id: account.clone(),
                    other_nickname: super::display::names::account_name(ui, account),
                    unread_count: 0,
                    e2ee_enabled: true,
                    pending_message: None,
                });
            }
            if let Some(conversation) = ui
                .dm_conversations
                .iter_mut()
                .find(|conversation| conversation.dm_id == id)
                && outgoing
                && conversation
                    .pending_message
                    .as_ref()
                    .is_some_and(|(pending, content)| {
                        pending == &message.message_id && content == &message.content
                    })
            {
                conversation.pending_message = None;
                let key = format!("dm:{id}");
                if ui.drafts.get(&key) == Some(&message.content) {
                    ui.drafts.remove(&key);
                }
                if ui.active_dm_id.as_deref() == Some(&id) && ui.chat_input == message.content {
                    ui.remember_draft(String::new());
                }
                if let Some((gateway, auth)) = &ui.olm_scope {
                    let key = (gateway.clone(), auth.clone(), account.clone());
                    if ui.olm_saved_drafts.get(&key) == Some(&message.content) {
                        ui.olm_saved_drafts.remove(&key);
                    }
                }
            }
            let history = ui.dm_messages.entry(id.clone()).or_default();
            if history
                .iter()
                .any(|item| item.message_id == message.message_id)
            {
                return;
            }
            history.push(ChatMessage {
                message_id: message.message_id.clone(),
                sender_id: message.sender_account_id.clone(),
                content: message.content.clone(),
                timestamp: message.timestamp,
                edited: false,
                reactions: HashMap::new(),
                reply_to: None,
            });
            if !outgoing
                && ui.active_dm_id.as_deref() != Some(&id)
                && let Some(conversation) = ui
                    .dm_conversations
                    .iter_mut()
                    .find(|conversation| conversation.dm_id == id)
            {
                conversation.unread_count = conversation.unread_count.saturating_add(1);
            }
            ui.scroll_bottom = true;
        }
        _ => {}
    }
    if let Err(error) = super::send::persistence::save(ui) {
        tracing::error!(%error, "could not persist encrypted delivery state");
        ui.dm_error = Some("Could not save encrypted delivery state.".into());
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/olm/ui/tests/mod.rs"]
mod olm_tests;
