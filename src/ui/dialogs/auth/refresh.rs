//! Browser approval UI. Login secrets stay inside the network/account module.
use crate::ui::slint::MainWindow;
use crate::{
    AppState,
    net::account::{self},
};
use slint::ComponentHandle;
use std::{cell::RefCell, rc::Rc, sync::mpsc, time::Duration};

use super::{Controls, Update, browser, profile::apply_profile};
pub(super) fn start(
    window: &MainWindow,
    state: &Rc<RefCell<AppState>>,
    controls: &Rc<RefCell<Controls>>,
    sender: mpsc::Sender<(u64, Update)>,
    receiver: mpsc::Receiver<(u64, Update)>,
) -> slint::Timer {
    let controls = controls.clone();
    let mut profiles = account::subscribe_profiles();
    let mut last_profile_refresh: Option<std::time::Instant> = None;
    let mut refreshing: Option<tokio::task::JoinHandle<()>> = None;
    let mut was_settings_open = false;
    let timer = slint::Timer::default();
    let state = state.clone();
    let weak = window.as_weak();
    timer.start(slint::TimerMode::Repeated, Duration::from_millis(100), move || {
        let Some(window) = weak.upgrade() else { return };
        if profiles.has_changed().unwrap_or(false) {
            let update = profiles.borrow_and_update().clone();
            if let Some(update) = update {
                let mut state = state.borrow_mut();
                if window.global::<crate::ui::slint::SessionState>().get_account_authenticated() && update.epoch == account::enrollment_epoch() && update.public_key == state.identity.pubkey_hex
                    && state.ui.central_account.as_ref().is_some_and(|current|current.user_id == update.user.user_id) {
                    apply_profile(&window, &mut state, update.user);
                }
            }
        }
        let settings_open = state.borrow().ui.settings_open;
        let settings_just_opened = settings_open && !was_settings_open;
        was_settings_open = settings_open;
        if refreshing.as_ref().is_some_and(|task|task.is_finished()) {refreshing=None;}
        let due = last_profile_refresh.is_none_or(|at|at.elapsed() >= Duration::from_secs(60))
            || (settings_just_opened && last_profile_refresh.is_none_or(|at|at.elapsed() >= Duration::from_secs(5)));
        if due && refreshing.is_none() && !controls.borrow().busy && window.global::<crate::ui::slint::SessionState>().get_account_authenticated()
            && state.borrow().ui.central_account.is_some() {
            let identity = state.borrow().identity.clone();
            last_profile_refresh = Some(std::time::Instant::now());
            refreshing = Some(tokio::spawn(async move { let _ = account::refresh_profile(&identity).await; }));
        }
        while let Ok((generation, update)) = receiver.try_recv() {
            let mut control = controls.borrow_mut();
            if generation != control.generation { continue; }
            match update {
                Update::Approval { uri, key } => {
                    if control.cancelled { continue; }
                    window.global::<crate::ui::slint::SessionState>().set_account_public_key(key.into());
                    window.global::<crate::ui::slint::SessionState>().set_account_status(crate::ui::i18n::text("Confirm this device in your browser. Compare the public key before approving.").into());
                    browser(&uri);
                    control.approval_uri = Some(uri);
                }
                Update::SignedIn(result) => {
                    control.cancel = None;
                    control.approval_uri = None;
                    if control.cancelled && result.is_ok() {
                        // Cancel can race an already queued successful result. Revoke what
                        // was saved before permitting any replacement login.
                        if let Some(identity) = control.flow_identity.take() {
                            let sender = sender.clone();
                            tokio::spawn(async move {
                                let result = account::sign_out(&identity).await.map_err(|e| e.to_string());
                                let _ = sender.send((generation, Update::SignedOut(result)));
                            });
                            continue;
                        }
                    }
                    control.flow_identity = None;
                    control.busy = false;
                    window.global::<crate::ui::slint::SessionState>().set_account_signing_in(false);
                    if control.cancelled {
                        window.global::<crate::ui::slint::SessionState>().set_account_status(crate::ui::i18n::text("Sign-in cancelled.").into());
                        continue;
                    }
                    match result {
                        Ok(user) => {
                            window.global::<crate::ui::slint::SessionState>().set_account_authenticated(true);
                            window.global::<crate::ui::slint::SessionState>().set_profile_display_name(user.display_name.clone().into());
                            window.global::<crate::ui::slint::SessionState>().set_profile_saving(false);
                            window.global::<crate::ui::slint::SessionState>().set_avatar_saving(false);
                            window.global::<crate::ui::slint::SessionState>().set_avatar_error("".into());
                            window.global::<crate::ui::slint::SessionState>().set_avatar_crop_open(false);
                            window.global::<crate::ui::slint::SessionState>().set_avatar_source(slint::Image::default());
                            apply_profile(&window, &mut state.borrow_mut(), user);
                            window.global::<crate::ui::slint::SessionState>().set_account_status("".into());
                            state.borrow_mut().ui.connection.authentication_required = false;
                            crate::ui::dialogs::connect::restore(&mut state.borrow_mut(), true);
                        }
                        Err(error) => window.global::<crate::ui::slint::SessionState>().set_account_status(error.into()),
                    }
                }
                Update::SignedOut(result) => {
                    control.busy = false;
                    window.global::<crate::ui::slint::SessionState>().set_account_signing_in(false);
                    window.global::<crate::ui::slint::SessionState>().set_account_status(result.err().unwrap_or_default().into());
                }
            }
        }
    });
    timer
}
