//! Browser approval UI. Login secrets stay inside the network/account module.
use super::slint::MainWindow;
use crate::{
    AppState,
    net::{
        self,
        account::{self, LoginEvent},
    },
};
use slint::ComponentHandle;
use std::{cell::RefCell, rc::Rc, sync::mpsc, time::Duration};

#[derive(Default)]
struct Controls {
    generation: u64,
    busy: bool,
    cancelled: bool,
    flow_identity: Option<crate::identity::Identity>,
    cancel: Option<tokio::sync::watch::Sender<bool>>,
    approval_uri: Option<String>,
}
enum Update {
    Approval { uri: String, key: String },
    SignedIn(Result<account::AccountSummary, String>),
    SignedOut(Result<(), String>),
}
fn browser(uri: &str) {
    // No shell and no device/refresh token in this public approval URL.
    if let Err(error) = std::process::Command::new("xdg-open").arg(uri).spawn() {
        tracing::warn!(%error, "could not open Central approval page");
    }
}

/// Apply a fresh public profile without overwriting an unsaved name draft.
pub(super) fn apply_profile(
    window: &MainWindow,
    state: &mut AppState,
    user: account::AccountSummary,
) {
    let previous = state.ui.central_account.as_ref();
    if previous.is_none_or(|old| {
        old.user_id != user.user_id
            || window.get_profile_display_name().as_str() == old.display_name
    }) || window.get_profile_display_name().is_empty()
    {
        window.set_profile_display_name(user.display_name.clone().into());
    }
    window.set_profile_initials(user.display_name.chars().take(2).collect::<String>().into());
    window.set_account_name(user.display_name.clone().into());
    state
        .ui
        .apply_central_profile(&state.identity.pubkey_hex, user);
}

/// Returned timer must stay alive for the window lifetime.
pub fn wire(window: &MainWindow, state: &Rc<RefCell<AppState>>) -> slint::Timer {
    let controls = Rc::new(RefCell::new(Controls::default()));
    // Drop the Ref before any successful branch mutates UI profile state.
    let current = {
        let state = state.borrow();
        account::current(&state.identity)
    };
    match current {
        Ok(Some(user)) => {
            window.set_account_authenticated(true);
            apply_profile(window, &mut state.borrow_mut(), user);
        }
        Ok(None) => (),
        Err(error) => window.set_account_status(error.to_string().into()),
    }
    super::connection::restore(&mut state.borrow_mut(), window.get_account_authenticated());
    let (sender, receiver) = mpsc::channel();
    {
        let controls = controls.clone();
        let state = state.clone();
        let weak = window.as_weak();
        let sender = sender.clone();
        window.on_account_sign_in(move || {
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
            window.set_account_signing_in(true);
            window.set_account_status(super::i18n::text("Preparing browser sign-in...").into());
            window.set_account_public_key("".into());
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
        window.on_account_cancel(move || {
            let mut control = controls.borrow_mut();
            let Some(cancel) = control.cancel.as_ref() else {
                return;
            };
            let _ = cancel.send(true);
            control.cancelled = true;
            control.approval_uri = None;
            if let Some(window) = weak.upgrade() {
                window.set_account_public_key("".into());
                window.set_account_status(super::i18n::text("Cancelling sign-in...").into());
            }
        });
    }
    {
        let controls = controls.clone();
        window.on_account_open_browser(move || {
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
        window.on_account_sign_out(move || {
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
            window.set_profile_display_name("".into());
            window.set_profile_error("".into());
            window.set_profile_saving(false);
            window.set_avatar_saving(false);
            window.set_profile_initials("".into());
            window.set_own_avatar(slint::Image::default());
            window.set_has_avatar(false);
            let s = state.borrow();
            let identity = s.identity.clone();
            let net = s.net.clone();
            let sender = sender.clone();
            window.set_account_authenticated(false);
            window.set_account_signing_in(true);
            window.set_account_name("".into());
            window.set_account_status(super::i18n::text("Signing out...").into());
            tokio::spawn(async move {
                net.send(net::NetCommand::Disconnect).await;
                let result = account::sign_out(&identity)
                    .await
                    .map_err(|e| e.to_string());
                let _ = sender.send((generation, Update::SignedOut(result)));
            });
        });
    }
    {
        let weak = window.as_weak();
        let state = state.clone();
        let controls = controls.clone();
        window.on_save_profile_name(move |name| {
            let Some(window) = weak.upgrade() else { return };
            if window.get_profile_saving()
                || controls.borrow().busy
                || !window.get_account_authenticated()
            {
                return;
            }
            let identity = state.borrow().identity.clone();
            let user_id = state
                .borrow()
                .ui
                .central_account
                .as_ref()
                .map(|user| user.user_id.clone());
            let generation = controls.borrow().generation;
            let epoch = account::enrollment_epoch();
            window.set_profile_saving(true);
            window.set_profile_error("".into());
            let state = state.clone();
            let controls = controls.clone();
            let weak = weak.clone();
            let result = slint::spawn_local(async move {
                let request_identity = identity.clone();
                let submitted_name = name.to_string();
                let requested_name = submitted_name.clone();
                let result = tokio::spawn(async move {
                    account::set_display_name(&request_identity, &requested_name, epoch).await
                })
                .await;
                let Some(window) = weak.upgrade() else { return };
                if generation != controls.borrow().generation
                    || epoch != account::enrollment_epoch()
                    || !window.get_account_authenticated()
                    || state.borrow().identity.pubkey_hex != identity.pubkey_hex
                    || state
                        .borrow()
                        .ui
                        .central_account
                        .as_ref()
                        .map(|user| &user.user_id)
                        != user_id.as_ref()
                {
                    return;
                }
                window.set_profile_saving(false);
                match result {
                    Ok(Ok(user)) => {
                        if window.get_profile_display_name().as_str() == submitted_name {
                            window.set_profile_display_name(user.display_name.clone().into());
                        }
                        apply_profile(&window, &mut state.borrow_mut(), user);
                    }
                    Ok(Err(error)) => {
                        window.set_profile_error(super::i18n::text(&error.to_string()).into())
                    }
                    Err(_) => window.set_profile_error(
                        super::i18n::text("Could not save profile. Try again.").into(),
                    ),
                }
            });
            if result.is_err() {
                window.set_profile_saving(false);
                window.set_profile_error(
                    super::i18n::text("Could not save profile. Try again.").into(),
                );
            }
        });
    }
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
                if window.get_account_authenticated() && update.epoch == account::enrollment_epoch() && update.public_key == state.identity.pubkey_hex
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
        if due && refreshing.is_none() && !controls.borrow().busy && window.get_account_authenticated()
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
                    window.set_account_public_key(key.into());
                    window.set_account_status(super::i18n::text("Confirm this device in your browser. Compare the public key before approving.").into());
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
                    window.set_account_signing_in(false);
                    if control.cancelled {
                        window.set_account_status(super::i18n::text("Sign-in cancelled.").into());
                        continue;
                    }
                    match result {
                        Ok(user) => {
                            window.set_account_authenticated(true);
                            window.set_profile_display_name(user.display_name.clone().into());
                            window.set_profile_saving(false);
                            window.set_avatar_saving(false);
                            window.set_avatar_error("".into());
                            window.set_avatar_crop_open(false);
                            window.set_avatar_source(slint::Image::default());
                            apply_profile(&window, &mut state.borrow_mut(), user);
                            window.set_account_status("".into());
                            state.borrow_mut().ui.connection.authentication_required = false;
                            super::connection::restore(&mut state.borrow_mut(), true);
                        }
                        Err(error) => window.set_account_status(error.into()),
                    }
                }
                Update::SignedOut(result) => {
                    control.busy = false;
                    window.set_account_signing_in(false);
                    window.set_account_status(result.err().unwrap_or_default().into());
                }
            }
        }
    });
    timer
}
