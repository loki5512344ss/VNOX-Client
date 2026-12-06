//! Browser approval UI. Login secrets stay inside the network/account module.
use crate::ui::slint::MainWindow;
use crate::{
    AppState,
    net::account::{self, LoginEvent},
};
use slint::ComponentHandle;
use std::{cell::RefCell, rc::Rc, sync::mpsc};

use super::{Controls, Update, browser};
pub(super) fn wire(
    window: &MainWindow,
    state: &Rc<RefCell<AppState>>,
    controls: &Rc<RefCell<Controls>>,
    sender: &mpsc::Sender<(u64, Update)>,
) {
    {
        let controls = controls.clone();
        let state = state.clone();
        let weak = window.as_weak();
        let sender = sender.clone();
        window
            .global::<crate::ui::slint::SessionState>()
            .on_account_sign_in(move || {
                let Some(window) = weak.upgrade() else { return };
                let mut control = controls.borrow_mut();
                if control.busy {
                    return;
                }
                control.busy = true;
                control.cancelled = false;
                control.generation += 1;
                let generation = control.generation;
                let (cancel, cancellation) = tokio::sync::watch::channel(false);
                control.cancel = Some(cancel);
                control.approval_uri = None;
                window
                    .global::<crate::ui::slint::SessionState>()
                    .set_account_signing_in(true);
                window
                    .global::<crate::ui::slint::SessionState>()
                    .set_account_status(
                        crate::ui::i18n::text("Preparing browser sign-in...").into(),
                    );
                window
                    .global::<crate::ui::slint::SessionState>()
                    .set_account_public_key("".into());
                let identity = state.borrow().identity.clone();
                control.flow_identity = Some(identity.clone());
                let sender = sender.clone();
                tokio::spawn(async move {
                    let (updates, mut progress) = tokio::sync::mpsc::unbounded_channel();
                    let forward = sender.clone();
                    let forwarding = tokio::spawn(async move {
                        while let Some(LoginEvent::ApprovalRequired {
                            verification_uri,
                            public_key,
                            ..
                        }) = progress.recv().await
                        {
                            if forward
                                .send((
                                    generation,
                                    Update::Approval {
                                        uri: verification_uri,
                                        key: public_key,
                                    },
                                ))
                                .is_err()
                            {
                                break;
                            }
                        }
                    });
                    let result = account::sign_in(&identity, updates, cancellation)
                        .await
                        .map_err(|e| e.to_string());
                    forwarding.abort();
                    let _ = sender.send((generation, Update::SignedIn(result)));
                });
            });
    }
    {
        let controls = controls.clone();
        let weak = window.as_weak();
        window
            .global::<crate::ui::slint::SessionState>()
            .on_account_cancel(move || {
                let mut control = controls.borrow_mut();
                let Some(cancel) = control.cancel.as_ref() else {
                    return;
                };
                let _ = cancel.send(true);
                control.cancelled = true;
                control.approval_uri = None;
                if let Some(window) = weak.upgrade() {
                    window
                        .global::<crate::ui::slint::SessionState>()
                        .set_account_public_key("".into());
                    window
                        .global::<crate::ui::slint::SessionState>()
                        .set_account_status(crate::ui::i18n::text("Cancelling sign-in...").into());
                }
            });
    }
    {
        let controls = controls.clone();
        window
            .global::<crate::ui::slint::SessionState>()
            .on_account_open_browser(move || {
                if let Some(uri) = controls.borrow().approval_uri.as_ref() {
                    browser(uri);
                }
            });
    }
    {
        let controls = controls.clone();
        let state = state.clone();
        let weak = window.as_weak();
        let sender = sender.clone();
        window
            .global::<crate::ui::slint::SessionState>()
            .on_account_sign_out(move || {
                let Some(window) = weak.upgrade() else { return };
                let mut control = controls.borrow_mut();
                if control.busy {
                    return;
                }
                control.busy = true;
                control.generation += 1;
                if let Some(cancel) = control.cancel.take() {
                    let _ = cancel.send(true);
                }
                let generation = control.generation;
                state.borrow_mut().ui.central_account = None;
                window
                    .global::<crate::ui::slint::SessionState>()
                    .set_profile_display_name("".into());
                window
                    .global::<crate::ui::slint::SessionState>()
                    .set_profile_error("".into());
                window
                    .global::<crate::ui::slint::SessionState>()
                    .set_profile_saving(false);
                window
                    .global::<crate::ui::slint::SessionState>()
                    .set_avatar_saving(false);
                window
                    .global::<crate::ui::slint::SessionState>()
                    .set_profile_initials("".into());
                window
                    .global::<crate::ui::slint::SessionState>()
                    .set_own_avatar(slint::Image::default());
                window
                    .global::<crate::ui::slint::SessionState>()
                    .set_has_avatar(false);
                let s = state.borrow();
                let identity = s.identity.clone();
                let net = s.net.clone();
                let sender = sender.clone();
                window
                    .global::<crate::ui::slint::SessionState>()
                    .set_account_authenticated(false);
                window
                    .global::<crate::ui::slint::SessionState>()
                    .set_account_signing_in(true);
                window
                    .global::<crate::ui::slint::SessionState>()
                    .set_account_name("".into());
                window
                    .global::<crate::ui::slint::SessionState>()
                    .set_account_status(crate::ui::i18n::text("Signing out...").into());
                tokio::spawn(async move {
                    net.send(crate::proto::types::NetCommand::Disconnect).await;
                    let result = account::sign_out(&identity)
                        .await
                        .map_err(|e| e.to_string());
                    let _ = sender.send((generation, Update::SignedOut(result)));
                });
            });
    }
}
