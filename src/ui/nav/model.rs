use crate::ui::state::UiState;
use slint::{ComponentHandle, SharedString};
type MainWindow = crate::ui::slint::MainWindow;
type DmItem = crate::ui::slint::DmItem;
type GuildItem = crate::ui::slint::GuildItem;
use crate::ui::app::bridge::model::{account_avatar, initials, replace_model};
pub(in crate::ui) fn sync_sidebar(window: &MainWindow, state: &UiState, own_nickname: &str) {
    crate::ui::dialogs::server::channels::sync(window, state);
    let guild_id = state.active_guild_id.as_deref();
    let channels = crate::ui::dialogs::server::channels::sidebar_channels(state);
    replace_model(
        window.global::<crate::ui::slint::NavState>().get_channels(),
        channels,
        |model| {
            window
                .global::<crate::ui::slint::NavState>()
                .set_channels(model)
        },
    );

    let guilds: Vec<GuildItem> = state
        .guilds
        .iter()
        .map(|g| {
            let short: String = g.name.chars().take(2).collect();
            GuildItem {
                guild_id: SharedString::from(g.guild_id.as_str()),
                name: SharedString::from(g.name.as_str()),
                short_name: SharedString::from(short),
                selected: Some(g.guild_id.as_str()) == guild_id,
            }
        })
        .collect();
    replace_model(
        window.global::<crate::ui::slint::NavState>().get_guilds(),
        guilds,
        |model| {
            window
                .global::<crate::ui::slint::NavState>()
                .set_guilds(model)
        },
    );

    let dms: Vec<DmItem> = state
        .dm_conversations
        .iter()
        .filter(|conversation| {
            state
                .dm_messages
                .get(&conversation.dm_id)
                .is_some_and(|messages| !messages.is_empty())
        })
        .map(|c| DmItem {
            dm_id: c.dm_id.as_str().into(),
            name: crate::ui::home::display::names::account_name(state, &c.other_account_id).into(),
            unread: c.unread_count.min(i32::MAX as u32) as i32,
            has_avatar: account_avatar(state, &c.other_account_id).size().width > 0,
            avatar: account_avatar(state, &c.other_account_id),
            avatar_text: initials(&crate::ui::home::display::names::account_name(
                state,
                &c.other_account_id,
            )),
        })
        .collect();
    replace_model(
        window
            .global::<crate::ui::slint::HomeState>()
            .get_dm_conversations(),
        dms,
        |model| {
            window
                .global::<crate::ui::slint::HomeState>()
                .set_dm_conversations(model)
        },
    );

    window
        .global::<crate::ui::slint::SessionState>()
        .set_username(SharedString::from(own_nickname));
    window
        .global::<crate::ui::slint::SessionState>()
        .set_own_initials(initials(own_nickname));
    let own_presence = state
        .central_account
        .as_ref()
        .and_then(|account| state.presences.get(&account.user_id))
        .or_else(|| {
            state
                .olm_scope
                .as_ref()
                .and_then(|(_, id)| state.presences.get(id))
        })
        .map_or("online", |presence| presence.status.as_str());
    window
        .global::<crate::ui::slint::SessionState>()
        .set_own_presence(own_presence.into());
    window
        .global::<crate::ui::slint::SessionState>()
        .set_user_status(crate::ui::app::bridge::model::presence_label(own_presence).into());
    window
        .global::<crate::ui::slint::NavState>()
        .set_show_dms(state.browsing_dms);
    window
        .global::<crate::ui::slint::HomeState>()
        .set_active_dm_id(state.active_dm_id.as_deref().unwrap_or("").into());
    window
        .global::<crate::ui::slint::ChatState>()
        .set_replying_to_message(SharedString::from(
            state.replying_to_message.as_deref().unwrap_or(""),
        ));
    window
        .global::<crate::ui::slint::ChatState>()
        .set_replying_to_sender(SharedString::from(state.replying_to_sender.as_str()));
    window
        .global::<crate::ui::slint::ChatState>()
        .set_replying_to_content(SharedString::from(state.replying_to_content.as_str()));
    window
        .global::<crate::ui::slint::NavState>()
        .set_active_channel_id(SharedString::from(
            state.active_channel.as_deref().unwrap_or(""),
        ));
    window
        .global::<crate::ui::slint::NavState>()
        .set_active_guild_idx(state.active_guild_id.clone().map_or(-1, |id| {
            state
                .guilds
                .iter()
                .position(|g| g.guild_id == id)
                .map_or(-1, |i| i as i32)
        }));
}
