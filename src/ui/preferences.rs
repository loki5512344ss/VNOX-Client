use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use super::state::UiState;

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct AudioPreferences {
    input_device: usize,
    output_device: usize,
    bitrate: Option<f32>,
    mode: usize,
    volume: Option<f32>,
}

fn path() -> PathBuf {
    dirs::config_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("vnox/audio.json")
}

pub fn load(state: &mut UiState) {
    let Ok(text) = std::fs::read_to_string(path()) else {
        return;
    };
    let Ok(prefs) = serde_json::from_str::<AudioPreferences>(&text) else {
        return;
    };
    state.mic_device = prefs.input_device;
    state.output_device = prefs.output_device;
    state.voice_bitrate = prefs.bitrate.unwrap_or(64.0).clamp(8.0, 128.0);
    state.vad_mode = prefs.mode.min(2);
    state.output_volume = prefs.volume.unwrap_or(90.0).clamp(0.0, 100.0);
}

pub fn save(state: &UiState) -> anyhow::Result<()> {
    let path = path();
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let preferences = AudioPreferences {
        input_device: state.mic_device,
        output_device: state.output_device,
        bitrate: Some(state.voice_bitrate),
        mode: state.vad_mode,
        volume: Some(state.output_volume),
    };
    std::fs::write(path, serde_json::to_vec_pretty(&preferences)?)?;
    Ok(())
}
