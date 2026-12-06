use crate::ui::state::UiState;
use slint::{ComponentHandle, SharedString};
type MainWindow = crate::ui::slint::MainWindow;
type FriendItem = crate::ui::slint::FriendItem;
use crate::ui::app::bridge::model::{initials, presence_label, replace_model};
pub(in crate::ui) fn sync_friends(window: &MainWindow, state: &UiState) {
    let friends: Vec<FriendItem> = state
        .friends
        .iter()
        .map(|f| FriendItem {
            user_id: SharedString::from(f.user_id.as_str()),
            nickname: SharedString::from(f.nickname.as_str()),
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
