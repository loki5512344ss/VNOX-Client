use crate::ui::state::{ConnState, UiState};
use slint::ComponentHandle;
type MainWindow = crate::ui::slint::MainWindow;
type MemberItem = crate::ui::slint::MemberItem;
use super::models::{members::set_members_state, messages::set_messages};
use crate::ui::app::bridge::model::replace_model;
pub(in crate::ui) fn sync_chat(window: &MainWindow, state: &UiState, own_user_id: &str) {
    let dm = state
        .active_dm_id
        .as_ref()
        .and_then(|id| state.dm_conversations.iter().find(|c| &c.dm_id == id));
    let channel = state
        .active_channel
        .as_ref()
        .and_then(|id| state.channels.iter().find(|c| &c.id == id));
    window
        .global::<crate::ui::slint::ChatState>()
        .set_is_dm(dm.is_some());
    window.global::<crate::ui::slint::ChatState>().set_e2ee_enabled(dm.is_some_and(|conversation| conversation.e2ee_enabled
        && !conversation.other_account_id.is_empty())
        && matches!((&state.conn, &state.olm_ready), (ConnState::Connected { session_id, .. }, Some((ready, _))) if session_id == ready));
    window
        .global::<crate::ui::slint::ChatState>()
        .set_dm_partner_name(dm.map_or("", |c| c.other_nickname.as_str()).into());
    window
        .global::<crate::ui::slint::NavState>()
        .set_show_voice(state.showing_voice);
    window.global::<crate::ui::slint::NavState>().set_show_chat(
        !state.showing_voice
            && (dm.is_some() || channel.is_some_and(|channel| channel.kind == "text")),
    );
    window
        .global::<crate::ui::slint::NavState>()
        .set_show_friends(!state.showing_voice && dm.is_none() && channel.is_none());
    if let Some(dm) = dm {
        window
            .global::<crate::ui::slint::NavState>()
            .set_active_channel_name(dm.other_nickname.as_str().into());
        set_messages(
            window,
            state,
            state
                .dm_messages
                .get(&dm.dm_id)
                .map(Vec::as_slice)
                .unwrap_or_default(),
            own_user_id,
        );
        replace_model(
            window.global::<crate::ui::slint::ChatState>().get_members(),
            Vec::<MemberItem>::new(),
            |m| {
                window
                    .global::<crate::ui::slint::ChatState>()
                    .set_members(m)
            },
        );
    } else if let Some(channel) = channel {
        window
            .global::<crate::ui::slint::NavState>()
            .set_active_channel_name(channel.name.as_str().into());
        set_messages(
            window,
            state,
            state
                .messages
                .get(&channel.id)
                .map(Vec::as_slice)
                .unwrap_or_default(),
            own_user_id,
        );
        set_members_state(window, state, &channel.id, own_user_id);
    }
    // User edits are immediately written back through input-edited. Only a real
    // state change (navigation/send/edit) should replace the editor contents.
    if window
        .global::<crate::ui::slint::ChatState>()
        .get_input_text()
        .as_str()
        != state.chat_input
    {
        window
            .global::<crate::ui::slint::ChatState>()
            .set_input_text(state.chat_input.as_str().into());
    }
}
