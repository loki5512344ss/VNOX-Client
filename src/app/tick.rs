use super::AppState;
use super::bindings::sync_device_models;
use crate::ui;
use crate::ui::slint::MainWindow;
use slint::ComponentHandle;
use std::{cell::RefCell, rc::Rc, time::Duration};

pub(super) fn start(timer: &slint::Timer, window: &MainWindow, state: &Rc<RefCell<AppState>>) {
    {
        let state = state.clone();
        let weak = window.as_weak();
        timer.start(
            slint::TimerMode::Repeated,
            Duration::from_millis(16),
            move || {
                if let Some(win) = weak.upgrade() {
                    let mut s = state.borrow_mut();
                    if let Some(result) = s.device_refresh.take_ready() {
                        match result {
                            Ok(lists) => {
                                ui::settings::devices::apply_refresh(&mut s.ui, lists);
                                sync_device_models(&win, &s.ui);
                            }
                            Err(error) => tracing::warn!(%error, "cannot enumerate audio devices"),
                        }
                    }
                    if !s.ui.settings_open
                        && let Some(test) = s.microphone_test.as_ref()
                    {
                        test.stop();
                    }
                    if let Some(test) = s.microphone_test.as_ref() {
                        let running = test.running();
                        let level = test.level();
                        let error = test.take_error();
                        test.set_denoise(s.ui.noise_suppress);
                        test.set_volume(s.ui.output_volume);
                        s.ui.mic_test_running = running;
                        s.ui.mic_test_level = level.max(s.ui.mic_test_level * 0.85);
                        if error.is_some() {
                            s.ui.mic_test_error = error;
                        }
                        if !running {
                            s.microphone_test = None;
                        }
                    } else {
                        s.ui.mic_test_running = false;
                        s.ui.mic_test_level = 0.0;
                    }
                    if s.audio_shutdown.as_ref().is_some_and(|workers| {
                        workers.load(std::sync::atomic::Ordering::Acquire) == 0
                    }) {
                        s.audio_shutdown = None;
                    }
                    crate::ui::platform::update::process_net_events(&mut s);
                    if s.ui.connection.authentication_required {
                        win.global::<crate::ui::slint::SessionState>()
                            .set_account_authenticated(false);
                    }
                    let own_id = s.identity.pubkey_hex.clone();
                    let own_nick = s.identity.nickname.clone();
                    let own_pubkey = s.identity.pubkey_hex.clone();
                    crate::ui::app::bridge::sync_ui(&win, &s.ui, &own_id, &own_nick, &own_pubkey);
                    crate::ui::chat::media::runtime::tick(&win, &s);
                }
            },
        );
    }
}
