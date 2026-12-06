use crate::AppState;
use crate::ui::slint::MainWindow;
use crate::ui::state::ConnState;
use slint::ComponentHandle;
use std::{cell::RefCell, rc::Rc};
use vnox_client::proto::types::NetCommand;

pub(super) fn wire(window: &MainWindow, state: &Rc<RefCell<AppState>>) {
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
                let user_id = user_id.to_string();
                let s = state.borrow();
                let ConnState::Connected { session_id, .. } = &s.ui.conn else {
                    return;
                };
                let session_id = session_id.clone();
                let net = s.net.clone();
                drop(s);
                tokio::spawn(async move {
                    net.send(NetCommand::ForSession {
                        session_id,
                        command: Box::new(NetCommand::DmStart {
                            target_user_id: user_id,
                        }),
                    })
                    .await;
                });
            });
    }
}
