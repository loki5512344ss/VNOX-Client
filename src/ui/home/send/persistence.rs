//! Separate encrypted file: existing settings and Olm snapshot formats stay intact.
use crate::ui::state::dm::{DmDelivery, PendingDm};
use crate::ui::state::{ChatMessage, DmConversation, UiState};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use vnox_client::crypto::{
    identity::Identity,
    pending::{PendingRecord, PendingStore},
};

pub(crate) fn save(ui: &UiState) -> anyhow::Result<()> {
    let Some(store) = &ui.olm_pending_store else {
        return Ok(());
    };
    let mut records: Vec<_> = ui
        .olm_outbox
        .iter()
        .filter(|(_, item)| item.state != DmDelivery::Sent)
        .map(|(id, item)| PendingRecord {
            message_id: id.clone(),
            recipient_account_id: item
                .conversation_id
                .strip_prefix("olm:")
                .unwrap_or_default()
                .into(),
            content: item.content.clone(),
            timestamp: item.timestamp,
            failed: matches!(item.state, DmDelivery::Failed(_)),
        })
        .collect();
    records.sort_by(|a, b| {
        a.timestamp
            .cmp(&b.timestamp)
            .then_with(|| a.message_id.cmp(&b.message_id))
    });
    store.save(&records)
}

pub(crate) fn save_drafts(ui: &UiState) -> anyhow::Result<()> {
    let Some(store) = &ui.olm_pending_store else {
        return Ok(());
    };
    let drafts: BTreeMap<_, _> = ui
        .drafts
        .iter()
        .filter_map(|(key, text)| {
            let account = key.strip_prefix("dm:olm:")?;
            (crate::ui::home::olm::canonical_account(account) && !text.is_empty())
                .then(|| (account.to_owned(), text.clone()))
        })
        .collect();
    store.save_drafts(&drafts)
}

pub(crate) fn open(ui: &mut UiState, identity: &Identity) -> anyhow::Result<()> {
    let Some((gateway, _)) = &ui.olm_scope else {
        return Ok(());
    };
    let scope = format!("{gateway}:{}", identity.pubkey_hex);
    let hash = vnox_client::util::encoding::hex::encode(&Sha256::digest(scope.as_bytes()));
    let path = vnox_client::util::platform::paths::config_dir()
        .ok_or_else(|| anyhow::anyhow!("configuration directory unavailable"))?
        .join("Vnox")
        .join("pending-dm")
        .join(format!("{hash}.bin"));
    ui.olm_pending_store = None;
    let store = PendingStore::open(path, identity, gateway)?;
    let pending = store.load()?;
    let drafts = store.load_drafts()?;
    for (account, text) in drafts {
        let id = format!("olm:{account}");
        let key = format!("dm:{id}");
        if !ui.dm_conversations.iter().any(|dm| dm.dm_id == id) {
            ui.dm_conversations.push(DmConversation {
                dm_id: id.clone(),
                other_nickname: crate::ui::home::display::names::account_name(ui, &account),
                other_account_id: account,
                unread_count: 0,
                e2ee_enabled: false,
                pending_message: None,
            });
        }
        // An existing entry (including an explicit empty draft) wins on reconnect.
        if let std::collections::hash_map::Entry::Vacant(entry) = ui.drafts.entry(key) {
            if ui.active_dm_id.as_deref() == Some(&id) && !ui.chat_input.is_empty() {
                entry.insert(ui.chat_input.clone());
            } else {
                entry.insert(text.clone());
                if ui.active_dm_id.as_deref() == Some(&id) {
                    ui.chat_input = text;
                }
            }
        }
    }
    for item in pending {
        let conversation_id = format!("olm:{}", item.recipient_account_id);
        if !ui
            .dm_conversations
            .iter()
            .any(|dm| dm.dm_id == conversation_id)
        {
            ui.dm_conversations.push(DmConversation {
                dm_id: conversation_id.clone(),
                other_account_id: item.recipient_account_id.clone(),
                other_nickname: crate::ui::home::display::names::account_name(
                    ui,
                    &item.recipient_account_id,
                ),
                unread_count: 0,
                e2ee_enabled: false,
                pending_message: None,
            });
        }
        ui.olm_outbox
            .entry(item.message_id.clone())
            .or_insert(PendingDm {
                conversation_id: conversation_id.clone(),
                content: item.content.clone(),
                timestamp: item.timestamp,
                state: if item.failed {
                    DmDelivery::Failed("Not sent. Retry when you are ready.".into())
                } else {
                    DmDelivery::Sending
                },
                session_id: None,
            });
        let history = ui.dm_messages.entry(conversation_id).or_default();
        if !history.iter().any(|row| row.message_id == item.message_id) {
            history.push(ChatMessage {
                message_id: item.message_id,
                sender_id: identity.pubkey_hex.clone(),
                content: item.content,
                timestamp: item.timestamp,
                edited: false,
                reactions: Default::default(),
                reply_to: None,
            });
        }
    }
    ui.olm_pending_store = Some(store);
    Ok(())
}
