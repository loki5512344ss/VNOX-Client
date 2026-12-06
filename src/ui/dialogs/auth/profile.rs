//! Browser approval UI. Login secrets stay inside the network/account module.
use crate::ui::slint::MainWindow;
use crate::{
    AppState,
    net::account::{self},
};
use slint::ComponentHandle;
use std::{cell::RefCell, rc::Rc};

use super::Controls;
/// Apply a fresh public profile without overwriting an unsaved name draft.
pub(in crate::ui) fn apply_profile(
    window: &MainWindow,
    state: &mut AppState,
    user: account::AccountSummary,
) {
    let previous = state.ui.central_account.as_ref();
    if previous.is_none_or(|old| {
        old.user_id != user.user_id
            || window
                .global::<crate::ui::slint::SessionState>()
                .get_profile_display_name()
                .as_str()
                == old.display_name
    }) || window
        .global::<crate::ui::slint::SessionState>()
        .get_profile_display_name()
        .is_empty()
    {
        window
            .global::<crate::ui::slint::SessionState>()
            .set_profile_display_name(user.display_name.clone().into());
    }
    window
        .global::<crate::ui::slint::SessionState>()
        .set_profile_initials(user.display_name.chars().take(2).collect::<String>().into());
    window
        .global::<crate::ui::slint::SessionState>()
        .set_account_name(user.display_name.clone().into());
    state
        .ui
        .apply_central_profile(&state.identity.pubkey_hex, user);
}
pub(super) fn wire(
    window: &MainWindow,
    state: &Rc<RefCell<AppState>>,
    controls: &Rc<RefCell<Controls>>,
) {
    {
        let weak = window.as_weak();
        let state = state.clone();
        let controls = controls.clone();
        window
            .global::<crate::ui::slint::SessionState>()
            .on_save_profile_name(move |name| {
                let Some(window) = weak.upgrade() else { return };
                if window
                    .global::<crate::ui::slint::SessionState>()
                    .get_profile_saving()
                    || controls.borrow().busy
                    || !window
                        .global::<crate::ui::slint::SessionState>()
                        .get_account_authenticated()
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
                window
                    .global::<crate::ui::slint::SessionState>()
                    .set_profile_saving(true);
                window
                    .global::<crate::ui::slint::SessionState>()
                    .set_profile_error("".into());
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
                        || !window
                            .global::<crate::ui::slint::SessionState>()
                            .get_account_authenticated()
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
                    window
                        .global::<crate::ui::slint::SessionState>()
                        .set_profile_saving(false);
                    match result {
                        Ok(Ok(user)) => {
                            if window
                                .global::<crate::ui::slint::SessionState>()
                                .get_profile_display_name()
                                .as_str()
                                == submitted_name
                            {
                                window
                                    .global::<crate::ui::slint::SessionState>()
                                    .set_profile_display_name(user.display_name.clone().into());
                            }
                            apply_profile(&window, &mut state.borrow_mut(), user);
                        }
                        Ok(Err(error)) => window
                            .global::<crate::ui::slint::SessionState>()
                            .set_profile_error(crate::ui::i18n::text(&error.to_string()).into()),
                        Err(_) => window
                            .global::<crate::ui::slint::SessionState>()
                            .set_profile_error(
                                crate::ui::i18n::text("Could not save profile. Try again.").into(),
                            ),
                    }
                });
                if result.is_err() {
                    window
                        .global::<crate::ui::slint::SessionState>()
                        .set_profile_saving(false);
                    window
                        .global::<crate::ui::slint::SessionState>()
                        .set_profile_error(
                            crate::ui::i18n::text("Could not save profile. Try again.").into(),
                        );
                }
            });
    }
}
