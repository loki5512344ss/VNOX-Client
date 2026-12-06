use crate::AppState;
use crate::ui::slint::MainWindow;
use crate::ui::state::ConnState;
use slint::ComponentHandle;
use std::{cell::RefCell, rc::Rc};

pub(super) fn webhooks(window: &MainWindow, state: &Rc<RefCell<AppState>>) {
    {
        let state = state.clone();
        let weak = window.as_weak();
        window
            .global::<crate::ui::slint::ChatState>()
            .on_open_webhooks(move || {
                let s = state.borrow();
                let Some(window) = weak.upgrade() else { return };
                if let Some(webhooks) = &s.webhooks {
                    let channel =
                        s.ui.active_channel
                            .as_deref()
                            .and_then(|id| s.ui.channels.iter().find(|c| c.id == id));
                    let scope = vnox_client::net::features::webhooks::Scope {
                        connection: s.connection_generation,
                        channel_id: channel.map(|c| c.id.clone()).unwrap_or_default(),
                        channel_name: channel.map(|c| c.name.clone()).unwrap_or_default(),
                        guild_id: channel.and_then(|c| c.guild_id.clone()).unwrap_or_default(),
                    };
                    if let Err(error) = webhooks.open(
                        &window,
                        scope,
                        matches!(s.ui.conn, ConnState::Connected { .. }),
                    ) {
                        tracing::warn!(%error,"Cannot open webhooks");
                    }
                }
            });
    }
}

pub(super) fn status_and_draft(window: &MainWindow, state: &Rc<RefCell<AppState>>) {
    {
        let state = state.clone();
        window
            .global::<crate::ui::slint::SessionState>()
            .on_dismiss_status(move || state.borrow_mut().ui.status_msg = None);
    }
    {
        let state = state.clone();
        window
            .global::<crate::ui::slint::ChatState>()
            .on_input_edited(move |text| state.borrow_mut().ui.remember_draft(text.to_string()));
    }
}

pub(super) fn views(window: &MainWindow, state: &Rc<RefCell<AppState>>) {
    {
        let state = state.clone();
        window
            .global::<crate::ui::slint::HomeState>()
            .on_friends_tab_changed(move |tab| state.borrow_mut().ui.friends_tab = tab.to_string());
    }
    {
        let state = state.clone();
        window
            .global::<crate::ui::slint::SettingsState>()
            .on_open_settings(move || {
                let mut s = state.borrow_mut();
                s.ui.settings_open = true;
                s.device_refresh.request();
            });
    }
    {
        let state = state.clone();
        window
            .global::<crate::ui::slint::NavState>()
            .on_show_voice_view(move || state.borrow_mut().ui.showing_voice = true);
    }
    {
        let state = state.clone();
        window
            .global::<crate::ui::slint::NavState>()
            .on_show_friends_view(move || state.borrow_mut().ui.select_friends());
    }
}

pub(super) fn close_settings(window: &MainWindow, state: &Rc<RefCell<AppState>>) {
    {
        let state = state.clone();
        let weak = window.as_weak();
        window
            .global::<crate::ui::slint::SettingsState>()
            .on_close_settings(move || {
                let mut state = state.borrow_mut();
                state.ui.settings_open = false;
                if let Some(test) = state.microphone_test.as_ref() {
                    test.stop();
                }
                state.ui.mic_test_running = false;
                if let Some(window) = weak.upgrade() {
                    crate::ui::appearance::bindings_restore(&window, &state.ui.appearance);
                }
            });
    }
}
