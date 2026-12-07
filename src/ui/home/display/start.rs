use crate::ui::state::{DmConversation, UiState};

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
