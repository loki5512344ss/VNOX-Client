use crate::ui::home::olm::canonical_account;
use crate::ui::state::{ConnState, UiState};
use vnox_client::proto::types::NetCommand;

pub(crate) fn olm_send_command(
    ui: &UiState,
    id: &str,
    content: &str,
) -> Result<NetCommand, &'static str> {
    if content.trim().is_empty() {
        return Err("Message is empty.");
    }
    if content.len() > 8192 {
        return Err("Message is too long (8192 bytes).");
    }
    let ConnState::Connected { session_id, .. } = &ui.conn else {
        return Err("Not connected. Your draft has been kept.");
    };
    let Some((ready_session, own)) = &ui.olm_ready else {
        return Err("Encrypted messaging is not ready. Your draft has been kept.");
    };
    if ready_session != session_id || !canonical_account(own) {
        return Err("Encrypted session changed. Your draft has been kept.");
    }
    let conversation = ui
        .active_dm_id
        .as_ref()
        .and_then(|id| {
            ui.dm_conversations
                .iter()
                .find(|conversation| &conversation.dm_id == id)
        })
        .ok_or("No encrypted conversation selected. Your draft has been kept.")?;
    if ui
        .olm_key_changes
        .values()
        .any(|(_, replacement)| replacement.account_id == conversation.other_account_id)
    {
        return Err(
            "The recipient identity changed. Compare fingerprints before trusting the new key.",
        );
    }
    if !canonical_account(&conversation.other_account_id)
        || conversation.dm_id != format!("olm:{}", conversation.other_account_id)
        || !canonical_account(id)
    {
        return Err(
            "This gateway has not supplied a verified recipient account. Your draft has been kept.",
        );
    }
    if ui
        .olm_outbox
        .values()
        .filter(|pending| pending.state == crate::ui::state::dm::DmDelivery::Sending)
        .count()
        >= 64
    {
        return Err("The encrypted send queue is full. Your draft has been kept.");
    }
    Ok(NetCommand::ForSession {
        session_id: session_id.clone(),
        command: Box::new(NetCommand::OlmSend {
            recipient_account_id: conversation.other_account_id.clone(),
            message_id: id.into(),
            content: content.into(),
            timestamp: ui
                .olm_outbox
                .get(id)
                .map(|pending| pending.timestamp)
                .unwrap_or_else(|| {
                    std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .map(|value| i64::try_from(value.as_millis()).unwrap_or(i64::MAX))
                        .unwrap_or_default()
                }),
        }),
    })
}
