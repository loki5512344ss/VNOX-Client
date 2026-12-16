//! Submission and retry of local encrypted messages.
use crate::ui::home::olm::olm_send_command;
use crate::ui::state::dm::{DmDelivery, PendingDm};
use crate::ui::state::{ChatMessage, UiState};
use std::collections::HashMap;
use vnox_client::proto::types::NetCommand;
pub(crate) mod persistence;
pub(in crate::ui) mod scope;
pub(crate) mod validation;

/// Bind a user's confirmation to the exact old/new device keys they reviewed.
pub(crate) fn trust_token(
    pair: &(
        vnox_client::proto::devices::PublicDevice,
        vnox_client::proto::devices::PublicDevice,
    ),
) -> String {
    use prost::Message;
    use sha2::{Digest, Sha256};
    let mut bytes = pair.0.encode_to_vec();
    bytes.extend(pair.1.encode_to_vec());
    vnox_client::util::encoding::hex::encode(&Sha256::digest(bytes))
}

/// Refuse cancellation until the durable transport can acknowledge it.
/// A failure reason describes the latest attempt, not whether an earlier attempt
/// retained ciphertext. Removing only the UI row would allow silent recovery.
pub(crate) fn discard_failed(ui: &mut UiState, id: &str) -> Result<(), &'static str> {
    let Some(pending) = ui.olm_outbox.get(id) else {
        return Err("Message not found.");
    };
    if !matches!(pending.state, DmDelivery::Failed(_)) {
        return Err("Only failed local messages can be removed.");
    }
    Err("Cannot cancel this encrypted send. Its original ciphertext and retry state are retained.")
}

/// Re-submit durable originals only after the replacement session is ready.
pub(crate) fn resume(ui: &mut UiState) -> Vec<NetCommand> {
    let Some((session, _)) = ui.olm_ready.clone() else {
        return Vec::new();
    };
    let mut pending: Vec<_> = ui
        .olm_outbox
        .iter()
        .filter(|(_, item)| {
            item.state == DmDelivery::Sending && item.session_id.as_ref() != Some(&session)
        })
        .map(|(id, item)| (id.clone(), item.clone()))
        .collect();
    pending.sort_by(|a, b| {
        a.1.timestamp
            .cmp(&b.1.timestamp)
            .then_with(|| a.0.cmp(&b.0))
    });
    let mut commands = Vec::new();
    for (id, item) in pending {
        let Some(account) = item.conversation_id.strip_prefix("olm:") else {
            continue;
        };
        if ui
            .olm_key_changes
            .values()
            .any(|(_, replacement)| replacement.account_id == account)
        {
            continue;
        }
        commands.push(NetCommand::ForSession {
            session_id: session.clone(),
            command: Box::new(NetCommand::OlmSend {
                recipient_account_id: account.into(),
                message_id: id.clone(),
                content: item.content,
                timestamp: item.timestamp,
            }),
        });
        if let Some(pending) = ui.olm_outbox.get_mut(&id) {
            pending.session_id = Some(session.clone());
        }
    }
    commands
}

pub(crate) fn failure_text(reason: &vnox_client::proto::types::OlmSendFailure) -> String {
    use vnox_client::proto::types::OlmSendFailure::*;
    crate::ui::i18n::text(match reason {
        NoDevices => "No registered devices for this recipient.",
        TooManyDevices => "The recipient has too many devices.",
        TooLarge => "Message is too long (8192 bytes).",
        QueueFull => "The encrypted send queue is full. Your draft has been kept.",
        NotReady => "Encrypted messaging is not ready. Your draft has been kept.",
        Timeout => "The node did not confirm this message. Retry uses the same encrypted message.",
        IdentityChanged => {
            "The recipient identity changed. Compare fingerprints before trusting the new key."
        }
        SessionChanged => "Encrypted session changed. Your draft has been kept.",
        InvalidRecipient => {
            "This gateway has not supplied a verified recipient account. Your draft has been kept."
        }
        StorageUnavailable => "Could not save the pending message. Your draft has been kept.",
        GatewayRejected => "The node rejected this encrypted message.",
    })
}

/// Validate before mutation, then show local echo and keep every pending payload.
pub(crate) fn queue_olm_send(
    ui: &mut UiState,
    id: &str,
    content: &str,
) -> Result<NetCommand, &'static str> {
    let mut command = olm_send_command(ui, id, content)?;
    let conversation_id = ui
        .active_dm_id
        .clone()
        .ok_or("No encrypted conversation selected.")?;
    let Some((session, own)) = ui.olm_ready.clone() else {
        return Err("Encrypted messaging is not ready. Your draft has been kept.");
    };
    let timestamp = ui
        .olm_outbox
        .get(id)
        .map(|entry| entry.timestamp)
        .unwrap_or_else(|| {
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|value| i64::try_from(value.as_millis()).unwrap_or(i64::MAX))
                .unwrap_or_default()
                .max(
                    ui.olm_outbox
                        .values()
                        .map(|entry| entry.timestamp.saturating_add(1))
                        .max()
                        .unwrap_or_default(),
                )
        });
    if let Some(existing) = ui.olm_outbox.get(id)
        && (existing.conversation_id != conversation_id || existing.content != content)
    {
        return Err("This message ID already belongs to another message.");
    }
    let is_new = !ui.olm_outbox.contains_key(id);
    let previous = ui.olm_outbox.insert(
        id.to_owned(),
        PendingDm {
            conversation_id: conversation_id.clone(),
            content: content.into(),
            timestamp,
            state: DmDelivery::Sending,
            session_id: Some(session),
        },
    );
    if persistence::save(ui).is_err() {
        if let Some(previous) = previous {
            ui.olm_outbox.insert(id.into(), previous);
        } else {
            ui.olm_outbox.remove(id);
        }
        return Err("Could not save the pending message. Your draft has been kept.");
    }
    if let NetCommand::ForSession { command, .. } = &mut command
        && let NetCommand::OlmSend {
            timestamp: sent, ..
        } = command.as_mut()
    {
        *sent = timestamp;
    }
    let history = ui.dm_messages.entry(conversation_id).or_default();
    if !history.iter().any(|message| message.message_id == id) {
        history.push(ChatMessage {
            message_id: id.into(),
            sender_id: own,
            content: content.into(),
            timestamp,
            edited: false,
            reactions: HashMap::new(),
            reply_to: None,
        });
    }
    if is_new {
        ui.remember_draft(String::new());
    }
    ui.dm_error = None;
    ui.scroll_bottom = true;
    Ok(command)
}
