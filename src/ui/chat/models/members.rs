use crate::ui::state::UiState;
use slint::{ComponentHandle, Model, SharedString, VecModel};
use std::rc::Rc;
type MainWindow = crate::ui::slint::MainWindow;
type MemberItem = crate::ui::slint::MemberItem;
use crate::ui::app::bridge::model::{initials, presence_key, presence_label, profile_avatar};
pub(in crate::ui) mod groups;
pub(in crate::ui) fn same_member(a: &MemberItem, b: &MemberItem) -> bool {
    a.user_id == b.user_id
        && a.nickname == b.nickname
        && a.status == b.status
        && a.presence == b.presence
        && a.role_name == b.role_name
        && a.avatar_text == b.avatar_text
        && a.is_own == b.is_own
        && a.has_avatar == b.has_avatar
        && (!a.has_avatar || a.avatar == b.avatar)
}

pub(in crate::ui) fn set_members_state(
    window: &MainWindow,
    state: &UiState,
    ch_id: &str,
    own_user_id: &str,
) {
    if let Some(ch) = state.channels.iter().find(|c| c.id == ch_id) {
        let items: Vec<MemberItem> = state
            .account_members(&ch.members)
            .into_iter()
            .map(|device| {
                let user_id = device.clone();
                let nick = state.nick_for(device);
                let is_own = user_id == own_user_id
                    || state
                        .member_profiles
                        .get(&user_id)
                        .zip(state.member_profiles.get(own_user_id))
                        .is_some_and(|(member, own)| !member.0.is_empty() && member.0 == own.0);
                // This client is connected whenever the member list is shown, so the local user
                // is online even though the server sends no presence update about oneself.
                let status = if is_own {
                    "online"
                } else {
                    state
                        .presences
                        .get(&user_id)
                        .or_else(|| {
                            state
                                .member_profiles
                                .get(&user_id)
                                .and_then(|p| state.presences.get(&p.0))
                        })
                        .map(|p| p.status.as_str())
                        .unwrap_or("")
                };
                let avatar = profile_avatar(
                    state,
                    if is_own { own_user_id } else { device },
                    own_user_id,
                );
                MemberItem {
                    role_name: state.primary_role(ch.guild_id.as_deref(), device).into(),
                    has_avatar: avatar.size().width > 0,
                    avatar,
                    avatar_text: initials(nick),
                    user_id: SharedString::from(user_id),
                    nickname: SharedString::from(nick),
                    status: if status.is_empty() {
                        String::new()
                    } else {
                        presence_label(status)
                    }
                    .into(),
                    presence: if status.is_empty() {
                        ""
                    } else {
                        presence_key(status)
                    }
                    .into(),
                    is_own,
                }
            })
            .collect();
        let current = window.global::<crate::ui::slint::ChatState>().get_members();
        if current.row_count() != items.len()
            || !current.iter().zip(&items).all(|(a, b)| same_member(&a, b))
        {
            window
                .global::<crate::ui::slint::ChatState>()
                .set_members(Rc::new(VecModel::from(items)).into());
        }
    }
}
