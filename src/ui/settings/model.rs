use crate::ui::state::UiState;
use slint::{ComponentHandle, SharedString};
type MainWindow = crate::ui::slint::MainWindow;

pub(in crate::ui) fn sync_settings(window: &MainWindow, state: &UiState, own_pubkey: &str) {
    window
        .global::<crate::ui::slint::SettingsState>()
        .set_identity_pubkey(SharedString::from(own_pubkey));
    window
        .global::<crate::ui::slint::SettingsState>()
        .set_vault_enabled(state.vault_enabled);
    window
        .global::<crate::ui::slint::SettingsState>()
        .set_voice_bitrate(state.voice_bitrate);
    window
        .global::<crate::ui::slint::SettingsState>()
        .set_vad_mode(state.vad_mode as i32);
    window
        .global::<crate::ui::slint::SettingsState>()
        .set_volume(state.output_volume);
    window
        .global::<crate::ui::slint::SettingsState>()
        .set_noise_suppress(state.noise_suppress);
    window
        .global::<crate::ui::slint::SettingsState>()
        .set_noise_suppress_available(cfg!(feature = "rnnoise"));
    window
        .global::<crate::ui::slint::SettingsState>()
        .set_mic_test_running(state.mic_test_running);
    window
        .global::<crate::ui::slint::SettingsState>()
        .set_mic_test_level(state.mic_test_level);
    window
        .global::<crate::ui::slint::SettingsState>()
        .set_mic_test_error(state.mic_test_error.as_deref().unwrap_or("").into());
    window
        .global::<crate::ui::slint::VoiceState>()
        .set_local_speaking(state.local_speaking);
    window
        .global::<crate::ui::slint::SettingsState>()
        .set_sounds_enabled(state.sounds.enabled);
    window
        .global::<crate::ui::slint::SettingsState>()
        .set_sounds_volume(state.sounds.volume);
    window
        .global::<crate::ui::slint::SettingsState>()
        .set_sounds_voice_room(state.sounds.voice_room);
    window
        .global::<crate::ui::slint::SettingsState>()
        .set_sounds_messages(state.sounds.messages);
    window
        .global::<crate::ui::slint::SettingsState>()
        .set_sounds_mentions(state.sounds.mentions);
    window
        .global::<crate::ui::slint::SettingsState>()
        .set_settings_open(state.settings_open);
    window
        .global::<crate::ui::slint::SettingsState>()
        .set_input_device_index(state.mic_device as i32);
    window
        .global::<crate::ui::slint::SettingsState>()
        .set_output_device_index(state.output_device as i32);

    window
        .global::<crate::ui::slint::SettingsState>()
        .set_passphrase_error(SharedString::from(
            state
                .settings_passphrase_error
                .as_ref()
                .map(ToString::to_string)
                .unwrap_or_default(),
        ));

    window
        .global::<crate::ui::slint::SettingsState>()
        .set_export_output(SharedString::from(
            state.settings_export_output.as_deref().unwrap_or(""),
        ));
    window
        .global::<crate::ui::slint::SettingsState>()
        .set_export_error(SharedString::from(
            state
                .settings_export_error
                .as_ref()
                .map(ToString::to_string)
                .unwrap_or_default(),
        ));

    window
        .global::<crate::ui::slint::SettingsState>()
        .set_import_error(SharedString::from(
            state
                .settings_import_error
                .as_ref()
                .map(ToString::to_string)
                .unwrap_or_default(),
        ));
}
