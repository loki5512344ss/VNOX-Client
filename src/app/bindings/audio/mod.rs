use crate::AppState;
use crate::ui;
use crate::ui::slint::MainWindow;
use crate::ui::state::UiState;
use slint::ComponentHandle;
use std::{cell::RefCell, rc::Rc};
use vnox_client::audio::sounds::SoundEvent;
use vnox_client::proto::types::NetCommand;

pub(super) fn devices(window: &MainWindow, state: &Rc<RefCell<AppState>>) {
    {
        let state = state.clone();
        window
            .global::<crate::ui::slint::SettingsState>()
            .on_refresh_audio_devices(move || state.borrow_mut().device_refresh.request());
    }
    {
        let state = state.clone();
        window
            .global::<crate::ui::slint::SettingsState>()
            .on_device_selected(move |input, output| {
                let mut s = state.borrow_mut();
                if let Some(test) = s.microphone_test.as_ref() {
                    test.stop();
                }
                crate::ui::settings::devices::select(
                    &mut s.ui,
                    input.max(0) as usize,
                    output.max(0) as usize,
                );
                if let Err(error) = crate::ui::settings::preferences::save(&s.ui) {
                    tracing::warn!(%error, "cannot save devices");
                }
            });
    }
    {
        let state = state.clone();
        window
            .global::<crate::ui::slint::SettingsState>()
            .on_noise_suppression_changed(move |enabled| {
                let mut s = state.borrow_mut();
                s.ui.noise_suppress = enabled && cfg!(feature = "rnnoise");
                if let Err(error) = crate::ui::settings::preferences::save(&s.ui) {
                    tracing::warn!(%error, "cannot save noise suppression");
                }
            });
    }
    {
        let state = state.clone();
        window
            .global::<crate::ui::slint::SettingsState>()
            .on_toggle_microphone_test(move || {
                let mut s = state.borrow_mut();
                if let Some(test) = s.microphone_test.as_ref() {
                    test.stop();
                    return;
                }
                s.ui.mic_test_error = None;
                let previous_workers = s
                    .audio
                    .take()
                    .map(|audio| audio.shutdown_signal())
                    .or_else(|| s.audio_shutdown.clone());
                s.audio_shutdown = previous_workers.clone();
                s.voice_channel = None;
                match vnox_client::audio::capture::monitor::MicrophoneTest::start(
                    s.ui.mic_device_id.clone(),
                    s.ui.output_device_id.clone(),
                    s.ui.noise_suppress,
                    s.ui.output_volume,
                    previous_workers,
                ) {
                    Ok(test) => {
                        s.microphone_test = Some(test);
                        s.ui.mic_test_running = true;
                    }
                    Err(error) => s.ui.mic_test_error = Some(error.to_string()),
                }
            });
    }
}

pub(super) fn ptt(window: &MainWindow, state: &Rc<RefCell<AppState>>) {
    {
        let state = state.clone();
        window
            .global::<crate::ui::slint::VoiceState>()
            .on_ptt_held(move |held| state.borrow_mut().ui.ptt_held = held);
    }
}

pub(super) fn settings(window: &MainWindow, state: &Rc<RefCell<AppState>>) {
    {
        let state = state.clone();
        window
            .global::<crate::ui::slint::SettingsState>()
            .on_audio_settings_changed(move |input, output, bitrate, mode, volume| {
                let mut s = state.borrow_mut();
                let old_devices = (s.ui.mic_device_id.clone(), s.ui.output_device_id.clone());
                crate::ui::settings::devices::select(
                    &mut s.ui,
                    input.max(0) as usize,
                    output.max(0) as usize,
                );
                if old_devices != (s.ui.mic_device_id.clone(), s.ui.output_device_id.clone())
                    && let Some(test) = s.microphone_test.as_ref()
                {
                    test.stop();
                }
                s.ui.voice_bitrate = bitrate.clamp(8.0, 128.0);
                let mode = mode.clamp(0, 2) as usize;
                if mode != s.ui.vad_mode {
                    // Only a real change counts as the person's own choice.
                    s.ui.vad_mode_chosen = true;
                }
                s.ui.vad_mode = mode;
                s.ui.output_volume = volume.clamp(0.0, 100.0);
                if let Err(error) = crate::ui::settings::preferences::save(&s.ui) {
                    s.ui.status_msg = Some(ui::i18n::Message::with(
                        "Cannot save audio settings: {error}",
                        vec![("error", error.to_string())],
                    ));
                }
            });
    }
}

pub(super) fn sounds_and_voice(window: &MainWindow, state: &Rc<RefCell<AppState>>) {
    {
        let state = state.clone();
        window
            .global::<crate::ui::slint::SettingsState>()
            .on_sound_settings_changed(move |enabled, volume, voice_room, messages, mentions| {
                let mut s = state.borrow_mut();
                s.ui.sounds = vnox_client::audio::sounds::SoundSettings {
                    enabled,
                    volume: volume.clamp(0.0, 100.0),
                    voice_room,
                    messages,
                    mentions,
                };
                if let Err(error) = crate::ui::settings::preferences::save(&s.ui) {
                    s.ui.status_msg = Some(ui::i18n::Message::with(
                        "Cannot save audio settings: {error}",
                        vec![("error", error.to_string())],
                    ));
                }
            });
    }
    {
        let state = state.clone();
        window
            .global::<crate::ui::slint::SettingsState>()
            .on_preview_sound(move || crate::ui::platform::sounds::preview(&state.borrow()));
    }

    {
        let state = state.clone();
        window
            .global::<crate::ui::slint::VoiceState>()
            .on_toggle_mic(move || {
                let mut s = state.borrow_mut();
                s.ui.mic_enabled = !s.ui.mic_enabled;
                let event = if s.ui.mic_enabled {
                    SoundEvent::MicUnmuted
                } else {
                    SoundEvent::MicMuted
                };
                crate::ui::platform::sounds::play(&s, event);
            });
    }

    {
        let state = state.clone();
        window
            .global::<crate::ui::slint::VoiceState>()
            .on_toggle_deafen(move || {
                let mut s = state.borrow_mut();
                s.ui.deafen = !s.ui.deafen;
                let event = if s.ui.deafen {
                    SoundEvent::Deafened
                } else {
                    SoundEvent::Undeafened
                };
                crate::ui::platform::sounds::play(&s, event);
            });
    }

    {
        let state = state.clone();
        window
            .global::<crate::ui::slint::VoiceState>()
            .on_leave_voice(move || {
                let mut s = state.borrow_mut();
                let voice_channels = s.ui.take_voice_leave_targets();
                let was_in_voice = s.audio.is_some();
                crate::ui::voice::pipeline::stop_voice(&mut s);
                if was_in_voice {
                    crate::ui::platform::sounds::play(&s, SoundEvent::VoiceLeft);
                }
                s.ui.showing_voice = false;
                s.ui.ptt_held = false;
                let net = s.net.clone();
                if !voice_channels.is_empty() {
                    tokio::spawn(async move {
                        for channel_id in voice_channels {
                            net.send(NetCommand::LeaveChannel { channel_id }).await;
                        }
                    });
                }
            });
    }
}

pub(in crate::app) fn sync_device_models(window: &MainWindow, ui: &UiState) {
    let model = |items: Vec<String>| {
        Rc::new(slint::VecModel::from(
            items
                .into_iter()
                .enumerate()
                .map(|(index, label)| {
                    // Position 0 is always the system default.
                    slint::SharedString::from(if index == 0 {
                        crate::ui::i18n::text("Default audio device")
                    } else {
                        label
                    })
                })
                .collect::<Vec<_>>(),
        ))
        .into()
    };
    window
        .global::<crate::ui::slint::SettingsState>()
        .set_input_devices(model(ui.device_lists.input_labels()));
    window
        .global::<crate::ui::slint::SettingsState>()
        .set_output_devices(model(ui.device_lists.output_labels()));
}
