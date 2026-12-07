use crate::ui::state::UiState;
use slint::{ComponentHandle, SharedString};
type MainWindow = crate::ui::slint::MainWindow;
type FriendItem = crate::ui::slint::FriendItem;
use crate::ui::app::bridge::model::{account_avatar, initials, presence_label, replace_model};
pub(crate) fn prepare_reply(state: &mut UiState, message: &str) {
    let messages = state
        .active_dm_id
        .as_ref()
        .and_then(|id| state.dm_messages.get(id))
        .or_else(|| {
            state
                .active_channel
                .as_ref()
                .and_then(|id| state.messages.get(id))
        });
    let Some(message) =
        messages.and_then(|messages| messages.iter().find(|m| m.message_id == message))
    else {
        return;
    };
    let sender = if state.active_dm_id.is_some() {
        super::display::names::account_name(state, &message.sender_id)
    } else {
        state.nick_for(&message.sender_id).to_owned()
    };
    state.replying_to_content = message.content.clone();
    state.replying_to_message = Some(message.message_id.clone());
    state.replying_to_sender = sender;
}
pub(crate) fn show_profile(window: &MainWindow, state: &UiState, account: &str) {
    let home = window.global::<crate::ui::slint::HomeState>();
    let name = super::display::names::account_name(state, account);
    let device = super::display::names::profile_device(state, account);
    let avatar = crate::ui::app::bridge::model::profile_avatar(state, device, "");
    let seed = crate::ui::voice::model::avatar_color(
        &avatar,
        crate::ui::tile_palette::initials_color(&name),
    );
    let rgb = crate::ui::tile_palette::tile_color(seed, false);
    home.set_profile_banner(slint::Color::from_rgb_u8(rgb[0], rgb[1], rgb[2]));
    home.set_profile_has_avatar(avatar.size().width > 0);
    home.set_profile_avatar(avatar);
    home.set_profile_initials(initials(&name));
    home.set_profile_is_friend(state.friends.iter().any(|f| f.user_id == account));
    home.set_profile_is_own(
        state
            .central_account
            .as_ref()
            .is_some_and(|own| own.user_id == account),
    );
    home.set_profile_dm_available(super::olm::canonical_account(account));
    home.set_profile_blocked(state.blocked_users.iter().any(|id| id == account));
    let presence = state
        .presences
        .get(account)
        .or_else(|| state.presences.get(device));
    let status = presence.map(|p| p.status.as_str());
    home.set_profile_presence(
        status
            .map(crate::ui::app::bridge::model::presence_key)
            .unwrap_or_default()
            .into(),
    );
    home.set_profile_custom_status(
        presence
            .and_then(|p| p.custom_status.as_deref())
            .unwrap_or_default()
            .into(),
    );
    home.set_profile_key_warning(
        if state
            .olm_key_changes
            .values()
            .any(|(_, replacement)| replacement.account_id == account)
        {
            crate::ui::i18n::text(
                "The recipient identity changed. Compare fingerprints before trusting the new key.",
            )
        } else {
            String::new()
        }
        .into(),
    );
    let voice = state.channels.iter().find(|channel| {
        channel.kind == "voice"
            && channel.guild_id == state.active_guild_id
            && channel.members.iter().any(|id| {
                id == device
                    || id == account
                    || state
                        .member_profiles
                        .get(id)
                        .is_some_and(|p| p.0 == account)
            })
    });
    home.set_profile_voice_id(
        voice
            .map(|channel| channel.id.as_str())
            .unwrap_or_default()
            .into(),
    );
    home.set_profile_voice_name(
        voice
            .map(|channel| channel.name.as_str())
            .unwrap_or_default()
            .into(),
    );
    home.set_profile_status(status.map(presence_label).unwrap_or_default().into());
    home.set_profile_name(name.into());
    home.set_profile_id(account.into());
}
pub(in crate::ui) fn sync_friends(window: &MainWindow, state: &UiState) {
    use super::display::names::account_name;
    let home = window.global::<crate::ui::slint::HomeState>();
    let profile = home.get_profile_id();
    if !profile.is_empty() {
        show_profile(window, state, &profile);
    }
    home.set_own_account_id(
        state
            .central_account
            .as_ref()
            .map_or("", |a| a.user_id.as_str())
            .into(),
    );
    let mut accounts = std::collections::BTreeSet::new();
    accounts.extend(state.friends.iter().map(|f| f.user_id.clone()));
    accounts.extend(
        state
            .member_profiles
            .values()
            .map(|p| p.0.clone())
            .filter(|id| !id.is_empty()),
    );
    if let Some(own) = &state.central_account {
        accounts.remove(&own.user_id);
    }
    let mut candidates: Vec<FriendItem> = accounts
        .into_iter()
        .map(|account| {
            let name = account_name(state, &account);
            let avatar = account_avatar(state, &account);
            FriendItem {
                user_id: account.into(),
                nickname: name.clone().into(),
                has_avatar: avatar.size().width > 0,
                avatar,
                avatar_text: initials(&name),
                ..Default::default()
            }
        })
        .collect();
    candidates.sort_by(|a, b| a.nickname.as_str().cmp(b.nickname.as_str()));
    replace_model(home.get_dm_candidates(), candidates, |model| {
        home.set_dm_candidates(model)
    });
    let friends: Vec<FriendItem> = state
        .friends
        .iter()
        .map(|f| FriendItem {
            user_id: SharedString::from(f.user_id.as_str()),
            nickname: SharedString::from(f.nickname.as_str()),
            has_avatar: account_avatar(state, &f.user_id).size().width > 0,
            avatar: account_avatar(state, &f.user_id),
            avatar_text: initials(&f.nickname),
            status_label: presence_label(
                state
                    .presences
                    .get(&f.user_id)
                    .map(|p| p.status.as_str())
                    .unwrap_or("online"),
            )
            .into(),
            status: SharedString::from(
                state
                    .presences
                    .get(&f.user_id)
                    .map(|p| p.status.as_str())
                    .unwrap_or("online"),
            ),
        })
        .collect();
    let online_count = friends.iter().filter(|f| f.status != "offline").count();
    window
        .global::<crate::ui::slint::HomeState>()
        .set_friends_online_count(i32::try_from(online_count).unwrap_or(i32::MAX));
    replace_model(
        window.global::<crate::ui::slint::HomeState>().get_friends(),
        friends,
        |model| {
            window
                .global::<crate::ui::slint::HomeState>()
                .set_friends(model)
        },
    );

    let pending: Vec<FriendItem> = state
        .pending_friend_requests
        .iter()
        .map(|f| FriendItem {
            user_id: SharedString::from(f.user_id.as_str()),
            nickname: SharedString::from(f.nickname.as_str()),
            has_avatar: account_avatar(state, &f.user_id).size().width > 0,
            avatar: account_avatar(state, &f.user_id),
            avatar_text: initials(&f.nickname),
            status: "pending".into(),
            status_label: presence_label("pending").into(),
        })
        .collect();
    replace_model(
        window
            .global::<crate::ui::slint::HomeState>()
            .get_pending_requests(),
        pending,
        |model| {
            window
                .global::<crate::ui::slint::HomeState>()
                .set_pending_requests(model)
        },
    );

    let blocked: Vec<SharedString> = state
        .blocked_users
        .iter()
        .map(|u| SharedString::from(u.as_str()))
        .collect();
    let blocked_accounts = state
        .blocked_users
        .iter()
        .map(|id| {
            let name = account_name(state, id);
            FriendItem {
                user_id: id.as_str().into(),
                nickname: name.clone().into(),
                has_avatar: account_avatar(state, id).size().width > 0,
                avatar: account_avatar(state, id),
                avatar_text: initials(&name),
                ..Default::default()
            }
        })
        .collect();
    replace_model(home.get_blocked_accounts(), blocked_accounts, |model| {
        home.set_blocked_accounts(model)
    });
    replace_model(
        window
            .global::<crate::ui::slint::HomeState>()
            .get_blocked_users(),
        blocked,
        |model| {
            window
                .global::<crate::ui::slint::HomeState>()
                .set_blocked_users(model)
        },
    );

    window
        .global::<crate::ui::slint::HomeState>()
        .set_friends_active_tab(SharedString::from(state.friends_tab.as_str()));
}
