use crate::AppState;
use crate::ui::slint::MainWindow;
use slint::{ComponentHandle, Model};
use std::{cell::RefCell, rc::Rc};
use vnox_client::proto::types::NetCommand;

pub(super) fn wire(window: &MainWindow, state: &Rc<RefCell<AppState>>) {
    {
        let state = state.clone();
        let weak = window.as_weak();
        window
            .global::<crate::ui::slint::HomeState>()
            .on_submit_profile_message(move |target, text| {
                let Some(window) = weak.upgrade() else {
                    return false;
                };
                let mut state = state.borrow_mut();
                let Some(send) = crate::ui::home::display::start::stage_profile_message(
                    &mut state.ui,
                    target.as_str(),
                    text.as_str(),
                ) else {
                    return false;
                };
                let chat = window.global::<crate::ui::slint::ChatState>();
                chat.set_input_text(state.ui.chat_input.as_str().into());
                chat.set_dm_error(
                    crate::ui::i18n::text(state.ui.dm_error.as_deref().unwrap_or("")).into(),
                );
                window
                    .global::<crate::ui::slint::SessionState>()
                    .set_status_text(
                        state
                            .ui
                            .status_msg
                            .as_ref()
                            .map(ToString::to_string)
                            .unwrap_or_default()
                            .into(),
                    );
                drop(state);
                if send {
                    chat.invoke_send_message("".into(), text);
                }
                true
            });
    }
    window
        .global::<crate::ui::slint::HomeState>()
        .on_filter_members(|members, group| {
            let mut members: Vec<_> = members
                .iter()
                .filter(|member| {
                    let bucket = crate::ui::chat::models::member_bucket(member);
                    bucket == group.as_str()
                })
                .collect();
            members.sort_by_key(|member| member.nickname.to_lowercase());
            Rc::new(slint::VecModel::from(members)).into()
        });
    window
        .global::<crate::ui::slint::HomeState>()
        .on_member_groups(|members| {
            let members: Vec<_> = members.iter().collect();
            let groups = crate::ui::chat::models::member_groups(&members)
                .into_iter()
                .map(slint::SharedString::from)
                .collect::<Vec<_>>();
            Rc::new(slint::VecModel::from(groups)).into()
        });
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
                    let state = state.borrow();
                    let account = state
                        .ui
                        .member_profiles
                        .get(id.as_str())
                        .map(|profile| profile.0.as_str())
                        .filter(|id| !id.is_empty())
                        .unwrap_or(id.as_str());
                    crate::ui::home::model::show_profile(&window, &state.ui, account);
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
