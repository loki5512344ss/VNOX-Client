use crate::AppState;
use crate::ui;
use crate::ui::slint::MainWindow;
use slint::ComponentHandle;
use std::{cell::RefCell, rc::Rc};
use vnox_client::proto::types::NetCommand;

pub(super) fn address(window: &MainWindow, state: &Rc<RefCell<AppState>>) {
    {
        let state = state.clone();
        window
            .global::<crate::ui::slint::SessionState>()
            .on_address_edited(move |text| state.borrow_mut().ui.connect_input = text.to_string());
    }
    {
        let state = state.clone();
        window
            .global::<crate::ui::slint::SessionState>()
            .on_auto_reconnect_changed(move |value| {
                ui::dialogs::connect::set_auto_reconnect(&mut state.borrow_mut(), value)
            });
    }
    {
        let state = state.clone();
        window
            .global::<crate::ui::slint::SessionState>()
            .on_invite_submit(move |code| {
                let mut state = state.borrow_mut();
                if state.ui.invite_busy {
                    return;
                }
                ui::dialogs::connect::invite_submit(&mut state, code.to_string());
            });
    }
}

pub(super) fn session(window: &MainWindow, state: &Rc<RefCell<AppState>>) {
    {
        let state = state.clone();
        let weak = window.as_weak();
        window
            .global::<crate::ui::slint::SessionState>()
            .on_connect(move |addr| {
                if let Some(window) = weak.upgrade() {
                    window
                        .global::<crate::ui::slint::SessionState>()
                        .set_node_list_open(false);
                }
                ui::dialogs::connect::connect(&mut state.borrow_mut(), addr.to_string());
            });
    }

    {
        // First trust: remember the confirmed fingerprint, then connect again.
        let state = state.clone();
        window
            .global::<crate::ui::slint::SessionState>()
            .on_trust_accept(move || {
                let mut s = state.borrow_mut();
                let Some(prompt) = s.ui.trust_prompt.take() else {
                    return;
                };
                if prompt.kind != ui::state::TrustPromptKind::FirstUse {
                    return;
                }
                if let Err(error) = s.net.trust().pin(&prompt.address, &prompt.received) {
                    tracing::warn!(%error, "could not save the trusted fingerprint");
                    s.ui.status_msg = Some("Could not save the trusted fingerprint".into());
                    return;
                }
                ui::dialogs::connect::connect(&mut s, prompt.address);
            });
    }

    {
        // A blocked change: forgetting is the only way forward and needs a new decision.
        let state = state.clone();
        window
            .global::<crate::ui::slint::SessionState>()
            .on_trust_forget(move || {
                let mut s = state.borrow_mut();
                let Some(prompt) = s.ui.trust_prompt.take() else {
                    return;
                };
                if let Err(error) = s.net.trust().forget(&prompt.address) {
                    tracing::warn!(%error, "could not forget the server");
                }
                s.ui.status_msg =
                    Some("Server forgotten. Connect again to review its fingerprint.".into());
            });
    }

    {
        let state = state.clone();
        window
            .global::<crate::ui::slint::SessionState>()
            .on_trust_dismiss(move || {
                state.borrow_mut().ui.trust_prompt = None;
            });
    }

    {
        let state = state.clone();
        window
            .global::<crate::ui::slint::SessionState>()
            .on_disconnect(move || {
                let mut s = state.borrow_mut();
                ui::dialogs::connect::disconnect(&mut s);
                let net = s.net.clone();
                drop(s);
                tokio::spawn(async move {
                    net.send(NetCommand::Disconnect).await;
                });
            });
    }
}

pub(super) fn bookmarks(window: &MainWindow, state: &Rc<RefCell<AppState>>) {
    {
        let state = state.clone();
        window
            .global::<crate::ui::slint::SessionState>()
            .on_add_bookmark(move |addr| {
                let mut s = state.borrow_mut();
                s.ui.connect_input = addr.to_string();
                s.ui.add_bookmark_from_input();
            });
    }

    {
        let state = state.clone();
        window
            .global::<crate::ui::slint::SessionState>()
            .on_remove_bookmark(move |address| {
                let addr = address.to_string();
                let mut s = state.borrow_mut();
                if let Some(idx) = s.ui.bookmarks.iter().position(|b| b.address == addr) {
                    s.ui.remove_bookmark(idx);
                }
            });
    }
}
