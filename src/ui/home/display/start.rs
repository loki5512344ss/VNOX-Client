use crate::ui::state::{DmConversation, UiState};

/// Retain inline text before submitting it. Existing target drafts require review.
/// None leaves the profile open; Some(false) opens a saved draft without sending it.
pub(crate) fn stage_profile_message(state: &mut UiState, target: &str, text: &str) -> Option<bool> {
    if text.trim().is_empty() || !start_local_dm(state, target) {
        return None;
    }
    let had_draft = !state.chat_input.is_empty();
    let staged = if had_draft {
        format!("{}\n{text}", state.chat_input)
    } else {
        text.to_owned()
    };
    state.dm_error = None;
    state.remember_draft(staged);
    if state.dm_error.is_some() {
        // Persistence reports its own error; the authoritative in-memory draft remains.
        return Some(false);
    }
    if !matches!(state.conn, crate::ui::state::ConnState::Connected { .. }) {
        let message = "Not connected to a server. Your draft has been kept.";
        state.dm_error = Some(message.into());
        state.status_msg = Some(message.into());
        return Some(false);
    }
    if had_draft {
        state.status_msg = Some("Review your combined draft before sending.".into());
    }
    Some(!had_draft)
}

/// Open one account-scoped conversation; empty conversations remain local until sent.
pub(crate) fn start_local_dm(state: &mut UiState, target: &str) -> bool {
    let account = if super::super::olm::canonical_account(target) {
        target.to_owned()
    } else if let Some((account, _)) = state.member_profiles.get(target)
        && super::super::olm::canonical_account(account)
    {
        account.clone()
    } else {
        state.status_msg = Some(
            "This node does not report the user's account. Direct messages are unavailable.".into(),
        );
        return false;
    };
    if state
        .central_account
        .as_ref()
        .is_some_and(|own| own.user_id == account)
    {
        return false;
    }
    let id = format!("olm:{account}");
    if !state.dm_conversations.iter().any(|dm| dm.dm_id == id) {
        let name = super::names::account_name(state, &account);
        state.dm_conversations.push(DmConversation {
            dm_id: id.clone(),
            other_account_id: account,
            other_nickname: name,
            unread_count: 0,
            e2ee_enabled: state.olm_ready.is_some(),
            pending_message: None,
        });
    }
    state.select_dm(id);
    true
}
