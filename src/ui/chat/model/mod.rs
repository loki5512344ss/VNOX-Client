use crate::ui::state::{ConnState, UiState};
use slint::ComponentHandle;
use vnox_client::util::encoding::hex;
type MainWindow = crate::ui::slint::MainWindow;
type MemberItem = crate::ui::slint::MemberItem;
use super::models::{members::set_members_state, messages::set_messages};
use crate::ui::app::bridge::model::replace_model;
pub(in crate::ui) fn sync_chat(window: &MainWindow, state: &UiState, own_user_id: &str) {
    let chat = window.global::<crate::ui::slint::ChatState>();
    chat.set_editing(state.editing_message_id.is_some());
    chat.set_dm_failed_count(
        state
            .olm_outbox
            .values()
            .filter(|item| {
                Some(&item.conversation_id) == state.active_dm_id.as_ref()
                    && matches!(item.state, crate::ui::state::dm::DmDelivery::Failed(_))
            })
            .count() as i32,
    );
    chat.set_dm_error(
        state
            .dm_error
            .as_deref()
            .map(crate::ui::i18n::text)
            .unwrap_or_default()
            .into(),
    );
    let changed = state
        .active_dm_id
        .as_deref()
        .and_then(|id| id.strip_prefix("olm:"))
        .and_then(|account| {
            state
                .olm_key_changes
                .values()
                .filter(|(_, device)| device.account_id == account)
                .min_by(|a, b| a.1.device_id.cmp(&b.1.device_id))
        });
    chat.set_dm_send_ready(changed.is_none() && matches!((&state.conn, &state.olm_ready), (ConnState::Connected { session_id, .. }, Some((ready, _))) if session_id == ready));
    let warning = changed.map(|(old, new)| {
        let fingerprint = |device: &vnox_client::proto::devices::PublicDevice| device.bundle.as_ref().map(|bundle| format!("{} / {}", hex::encode(&bundle.identity_ed25519), hex::encode(&bundle.identity_curve25519))).unwrap_or_default();
        format!("{}\n{}: {}\n{}: {}", crate::ui::i18n::text("The recipient identity changed. Compare fingerprints before trusting the new key."), crate::ui::i18n::text("Old key"), fingerprint(old), crate::ui::i18n::text("New key"), fingerprint(new))
    }).unwrap_or_default();
    chat.set_dm_key_warning(warning.into());
    chat.set_dm_key_token(
        changed
            .map(crate::ui::home::send::trust_token)
            .unwrap_or_default()
            .into(),
    );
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
    let partner = dm.map_or("", |c| c.other_account_id.as_str());
    let name = dm
        .map(|_| crate::ui::home::display::names::account_name(state, partner))
        .unwrap_or_default();
    let presence = state.presences.get(partner).or_else(|| {
        state
            .member_profiles
            .iter()
            .filter(|(_, profile)| profile.0 == partner)
            .find_map(|(device, _)| state.presences.get(device))
    });
    let chat = window.global::<crate::ui::slint::ChatState>();
    chat.set_dm_partner_id(partner.into());
    chat.set_dm_partner_initials(crate::ui::app::bridge::model::initials(&name));
    let partner_avatar = crate::ui::app::bridge::model::account_avatar(state, partner);
    chat.set_dm_partner_has_avatar(partner_avatar.size().width > 0);
    chat.set_dm_partner_avatar(partner_avatar);
    chat.set_dm_partner_presence(presence.map_or("", |p| p.status.as_str()).into());
    chat.set_dm_partner_status(
        presence
            .map(|p| crate::ui::app::bridge::model::presence_label(&p.status))
            .unwrap_or_default()
            .into(),
    );
    window.global::<crate::ui::slint::ChatState>().set_e2ee_enabled(dm.is_some_and(|conversation| conversation.e2ee_enabled
        && !conversation.other_account_id.is_empty())
        && matches!((&state.conn, &state.olm_ready), (ConnState::Connected { session_id, .. }, Some((ready, _))) if session_id == ready));
    window
        .global::<crate::ui::slint::ChatState>()
        .set_dm_partner_name(
            dm.map(|c| crate::ui::home::display::names::account_name(state, &c.other_account_id))
                .unwrap_or_default()
                .into(),
        );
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
            .set_active_channel_name(
                crate::ui::home::display::names::account_name(state, &dm.other_account_id).into(),
            );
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
