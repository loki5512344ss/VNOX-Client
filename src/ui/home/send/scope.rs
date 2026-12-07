//! Session resets preserve local history only within the same authenticated node scope.
use crate::ui::state::UiState;

pub(in crate::ui) fn begin_olm_scope(ui: &mut UiState, gateway: String, auth: String) {
    let same = ui.olm_scope.as_ref() == Some(&(gateway.clone(), auth.clone()));
    reset_olm_connection(ui, same);
    if !same {
        ui.olm_pending_store = None;
        ui.olm_outbox.clear();
        ui.olm_key_changes.clear();
        ui.dm_conversations.clear();
        ui.dm_messages.clear();
        ui.active_dm_id = None;
        ui.chat_input.clear();
        ui.drafts.retain(|key, _| !key.starts_with("dm:"));
        ui.last_home_dm_id = None;
        ui.last_server_channels.clear();
    }
    ui.olm_scope = Some((gateway, auth));
}

pub(in crate::ui) fn reset_olm_connection(ui: &mut UiState, restored: bool) {
    crate::ui::home::olm::cache_olm_drafts(ui);
    ui.olm_ready = None;
    if !restored {
        ui.dm_conversations.clear();
        ui.dm_messages.clear();
        ui.active_dm_id = None;
        ui.drafts.retain(|key, _| !key.starts_with("dm:"));
    }
    for conversation in &mut ui.dm_conversations {
        conversation.e2ee_enabled = false;
        conversation.pending_message = None;
    }
    for pending in ui.olm_outbox.values_mut() {
        if pending.state == crate::ui::state::dm::DmDelivery::Sending {
            pending.session_id = None;
        }
    }
}
