use crate::AppState;
use crate::ui;
use crate::ui::slint::MainWindow;
use slint::ComponentHandle;
use std::{cell::RefCell, rc::Rc};
use vnox_client::crypto::identity;

pub(super) fn wire(window: &MainWindow, state: &Rc<RefCell<AppState>>) {
    {
        let state = state.clone();
        window
            .global::<crate::ui::slint::SettingsState>()
            .on_set_passphrase(move |pass, confirm| {
                let mut s = state.borrow_mut();
                if pass != confirm {
                    s.ui.settings_passphrase_error = Some("Passphrases do not match".into());
                    return;
                }
                if pass.len() < 8 {
                    s.ui.settings_passphrase_error =
                        Some("Passphrase must be at least 8 characters".into());
                    return;
                }
                s.ui.settings_passphrase_error = None;
                let identity = s.identity.clone();
                drop(s);
                match identity::save(&identity, Some(pass.as_str())) {
                    Ok(()) => state.borrow_mut().ui.vault_enabled = true,
                    Err(e) => {
                        state.borrow_mut().ui.settings_passphrase_error =
                            Some(ui::i18n::Message::with(
                                "Could not update profile: {error}",
                                vec![("error", e.to_string())],
                            ))
                    }
                }
            });
    }

    {
        let state = state.clone();
        window
            .global::<crate::ui::slint::SettingsState>()
            .on_remove_passphrase(move || {
                let s = state.borrow();
                let identity = s.identity.clone();
                drop(s);
                match identity::save(&identity, None) {
                    Ok(()) => state.borrow_mut().ui.vault_enabled = false,
                    Err(e) => {
                        state.borrow_mut().ui.settings_passphrase_error =
                            Some(ui::i18n::Message::with(
                                "Could not update profile: {error}",
                                vec![("error", e.to_string())],
                            ))
                    }
                }
            });
    }

    {
        let state = state.clone();
        window
            .global::<crate::ui::slint::SettingsState>()
            .on_export_keyfile(move |pass, confirm| {
                let mut s = state.borrow_mut();
                if pass != confirm {
                    s.ui.settings_export_error = Some("Passphrases do not match".into());
                    return;
                }
                let passphrase = if pass.is_empty() {
                    None
                } else {
                    Some(pass.as_str())
                };
                let identity = s.identity.clone();
                drop(s);
                match identity::export_keyfile(&identity, passphrase) {
                    Ok(json) => {
                        let mut s = state.borrow_mut();
                        s.ui.settings_export_output = Some(json);
                        s.ui.settings_export_error = None;
                    }
                    Err(e) => {
                        let mut s = state.borrow_mut();
                        s.ui.settings_export_error = Some(ui::i18n::Message::with(
                            "Could not update profile: {error}",
                            vec![("error", e.to_string())],
                        ));
                    }
                }
            });
    }

    {
        let state = state.clone();
        window
            .global::<crate::ui::slint::SettingsState>()
            .on_import_keyfile(move |input, pass| {
                let input = input.to_string();
                let passphrase = if pass.is_empty() {
                    None
                } else {
                    Some(pass.as_str())
                };
                let mut s = state.borrow_mut();
                match identity::import_keyfile(&input, passphrase) {
                    Ok(identity) => {
                        if let Err(e) = identity::save(&identity, None) {
                            s.ui.settings_import_error = Some(ui::i18n::Message::with(
                                "Could not update profile: {error}",
                                vec![("error", e.to_string())],
                            ));
                        } else {
                            s.ui.settings_import_error = None;
                            s.ui.vault_enabled = false;
                            s.ui.status_msg =
                                Some("Profile imported. Restart Vnox to use your new keys.".into());
                        }
                    }
                    Err(e) => {
                        s.ui.settings_import_error = Some(ui::i18n::Message::with(
                            "Could not update profile: {error}",
                            vec![("error", e.to_string())],
                        ));
                    }
                }
            });
    }
}
