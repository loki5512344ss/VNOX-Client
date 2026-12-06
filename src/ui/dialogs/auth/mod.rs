//! Browser approval UI. Login secrets stay inside the network/account module.
use crate::ui::slint::MainWindow;
use crate::{
    AppState,
    net::account::{self},
};
use slint::ComponentHandle;
use std::{cell::RefCell, rc::Rc, sync::mpsc};

mod bindings;
mod profile;
mod refresh;
pub(in crate::ui) use profile::apply_profile;
#[derive(Default)]
struct Controls {
    generation: u64,
    busy: bool,
    cancelled: bool,
    flow_identity: Option<crate::crypto::identity::Identity>,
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
            window
                .global::<crate::ui::slint::SessionState>()
                .set_account_authenticated(true);
            apply_profile(window, &mut state.borrow_mut(), user);
        }
        Ok(None) => (),
        Err(error) => window
            .global::<crate::ui::slint::SessionState>()
            .set_account_status(error.to_string().into()),
    }
    crate::ui::dialogs::connect::restore(
        &mut state.borrow_mut(),
        window
            .global::<crate::ui::slint::SessionState>()
            .get_account_authenticated(),
    );
    let (sender, receiver) = mpsc::channel();
    bindings::wire(window, state, &controls, &sender);
    profile::wire(window, state, &controls);
    refresh::start(window, state, &controls, sender, receiver)
}
