use crate::AppState;
use crate::ui::slint::MainWindow;
use slint::{ComponentHandle, Model};
use std::{cell::RefCell, rc::Rc};
use vnox_client::proto::types::NetCommand;

pub(super) fn wire(window: &MainWindow, state: &Rc<RefCell<AppState>>) {
    {
        let state = state.clone();
        window
            .global::<crate::ui::slint::HomeState>()
            .on_set_blocked(move |id, blocked| {
                let net = state.borrow().net.clone();
                let user_id = id.to_string();
                tokio::spawn(async move {
                    net.send(if blocked {
                        NetCommand::BlockUser { user_id }
                    } else {
                        NetCommand::UnblockUser { user_id }
                    })
                    .await;
                });
            });
    }
    window
        .global::<crate::ui::slint::HomeState>()
        .on_filter_dm_candidates(|people, query| {
            let query = query.trim().to_lowercase();
            let items: Vec<_> = people
                .iter()
                .filter(|p| {
                    p.nickname.to_lowercase().contains(&query)
                        || p.user_id.to_lowercase().contains(&query)
                })
                .collect();
            Rc::new(slint::VecModel::from(items)).into()
        });
    let weak = window.as_weak();
    window
        .global::<crate::ui::slint::HomeState>()
        .on_open_new_dm(move || {
            if let Some(window) = weak.upgrade() {
                window
                    .global::<crate::ui::slint::HomeState>()
                    .set_dm_picker_open(true);
            }
        });
    let clipboard = RefCell::new(None::<arboard::Clipboard>);
    window
        .global::<crate::ui::slint::HomeState>()
        .on_copy_id(move |id| {
            let mut slot = clipboard.borrow_mut();
            if slot.is_none() {
                *slot = arboard::Clipboard::new().ok();
            }
            if let Some(clipboard) = slot.as_mut()
                && let Err(error) = clipboard.set_text(id.to_string())
            {
                tracing::warn!(%error, "could not copy account ID");
            }
        });
    {
        let state = state.clone();
        window
            .global::<crate::ui::slint::HomeState>()
            .on_member_account_id(move |device| {
                state
                    .borrow()
                    .ui
                    .member_profiles
                    .get(device.as_str())
                    .map(|p| p.0.as_str())
                    .unwrap_or_default()
                    .into()
            });
    }
    {
        let state = state.clone();
        let weak = window.as_weak();
        window
            .global::<crate::ui::slint::HomeState>()
            .on_show_profile(move |id| {
                if let Some(window) = weak.upgrade() {
                    crate::ui::home::model::show_profile(&window, &state.borrow().ui, id.as_str());
                }
            });
    }
    {
        let state = state.clone();
        window
            .global::<crate::ui::slint::HomeState>()
            .on_add_friend(move |user_id| {
                let user_id = user_id.to_string();
                let s = state.borrow();
                let net = s.net.clone();
                drop(s);
                tokio::spawn(async move {
                    net.send(NetCommand::FriendRequest {
                        target_user_id: user_id,
                    })
                    .await;
                });
            });
    }

    {
        let state = state.clone();
        window
            .global::<crate::ui::slint::HomeState>()
            .on_accept_friend(move |user_id| {
                let user_id = user_id.to_string();
                let s = state.borrow();
                let net = s.net.clone();
                drop(s);
                tokio::spawn(async move {
                    net.send(NetCommand::FriendAccept { user_id }).await;
                });
            });
    }

    {
        let state = state.clone();
        window
            .global::<crate::ui::slint::HomeState>()
            .on_decline_friend(move |user_id| {
                let user_id = user_id.to_string();
                let s = state.borrow();
                let net = s.net.clone();
                drop(s);
                tokio::spawn(async move {
                    net.send(NetCommand::FriendDecline { user_id }).await;
                });
            });
    }

    {
        let state = state.clone();
        window
            .global::<crate::ui::slint::HomeState>()
            .on_remove_friend(move |user_id| {
                let user_id = user_id.to_string();
                let s = state.borrow();
                let net = s.net.clone();
                drop(s);
                tokio::spawn(async move {
                    net.send(NetCommand::FriendRemove { user_id }).await;
                });
            });
    }

    {
        let state = state.clone();
        window
            .global::<crate::ui::slint::HomeState>()
            .on_start_dm(move |user_id| {
                crate::ui::home::display::start::start_local_dm(
                    &mut state.borrow_mut().ui,
                    user_id.as_str(),
                );
            });
    }
}
