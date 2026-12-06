pub mod config;
pub mod pipeline;
mod rnnoise;

pub use rnnoise::DenoiseState;

pub struct TransmitGate {
    pub mic_enabled: bool,
    pub vad_mode: u8,
    pub vad_threshold: f32,
    pub ptt_held: bool,
    pub input_volume: f32,
    pub noise_suppress: bool,
}

impl Default for TransmitGate {
    fn default() -> Self {
        Self {
            mic_enabled: true,
            vad_mode: 1,
            vad_threshold: 15.0,
            ptt_held: false,
            input_volume: 80.0,
            noise_suppress: false,
        }
    }
}

impl Clone for TransmitGate {
    fn clone(&self) -> Self {
        Self {
            mic_enabled: self.mic_enabled,
            vad_mode: self.vad_mode,
            vad_threshold: self.vad_threshold,
            ptt_held: self.ptt_held,
            input_volume: self.input_volume,
            noise_suppress: self.noise_suppress,
        }
    }
}

impl std::fmt::Debug for TransmitGate {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TransmitGate")
            .field("mic_enabled", &self.mic_enabled)
            .field("vad_mode", &self.vad_mode)
            .field("vad_threshold", &self.vad_threshold)
            .field("ptt_held", &self.ptt_held)
            .field("input_volume", &self.input_volume)
            .field("noise_suppress", &self.noise_suppress)
            .finish()
    }
}

pub fn frame_rms(pcm: &[f32]) -> f32 {
    if pcm.is_empty() {
        return 0.0;
    }
    let mean_sq: f32 = pcm.iter().map(|s| s * s).sum::<f32>() / pcm.len() as f32;
    mean_sq.sqrt()
}

fn vad_rms_threshold(ui_threshold: f32) -> f32 {
    0.002 + (ui_threshold.clamp(0.0, 100.0) / 100.0) * 0.118
}

/// Lowest RMS the automatic threshold may settle on (about -48 dBFS).
const VAD_MIN_THRESHOLD: f32 = 0.004;
/// How long transmission continues after the signal drops below the threshold.
const VAD_HANGOVER_MS: u32 = 300;

/// Voice activity detector with an automatically tracked noise floor.
///
/// The user threshold is only a ceiling: the detector opens a little above the measured
/// background noise, so quiet microphones work without manual tuning and noisy rooms do not
/// keep the channel open. A short hangover avoids clipping word endings.
#[derive(Debug, Clone)]
pub struct VoiceActivity {
    noise_floor: f32,
    hangover_ms: u32,
}

impl Default for VoiceActivity {
    fn default() -> Self {
        Self {
            noise_floor: 0.004,
            hangover_ms: 0,
        }
    }
}

impl VoiceActivity {
    /// Current opening threshold for the given ceiling.
    pub fn threshold(&self, ceiling: f32) -> f32 {
        (self.noise_floor * 3.0 + 0.002)
            .max(VAD_MIN_THRESHOLD)
            .min(ceiling.max(VAD_MIN_THRESHOLD))
    }

    /// Feeds one frame (`frame_ms` long) and tells whether it should be transmitted.
    pub fn update(&mut self, rms: f32, ceiling: f32, frame_ms: u32) -> bool {
        let threshold = self.threshold(ceiling);
        if rms >= threshold {
            self.hangover_ms = VAD_HANGOVER_MS;
            // Sustained sound the detector cannot tell from speech slowly raises the floor, so a
            // fan that starts mid-call stops holding the channel open.
            self.noise_floor += (rms.min(ceiling / 3.0) - self.noise_floor).max(0.0) * 0.0005;
            return true;
        }
        let rate = if rms < self.noise_floor { 0.2 } else { 0.02 };
        self.noise_floor += (rms - self.noise_floor) * rate;
        if self.hangover_ms > 0 {
            self.hangover_ms = self.hangover_ms.saturating_sub(frame_ms);
            return true;
        }
        false
    }
}

impl TransmitGate {
    pub fn apply_input_volume(pcm: &mut [f32], volume_pct: f32) {
        let gain = (volume_pct / 100.0).clamp(0.0, 2.0);
        if (gain - 1.0).abs() < f32::EPSILON {
            return;
        }
        for s in pcm {
            *s *= gain;
        }
    }

    /// Like [`should_transmit`](Self::should_transmit) but voice activation uses the adaptive
    /// detector in `vad` instead of a fixed threshold.
    pub fn decide(&self, pcm: &[f32], vad: &mut VoiceActivity, frame_ms: u32) -> bool {
        if self.mic_enabled && self.vad_mode == 1 {
            // The detector must see every frame to track the noise floor, even when muted
            // frames are skipped above.
            return vad.update(
                frame_rms(pcm),
                vad_rms_threshold(self.vad_threshold),
                frame_ms,
            );
        }
        self.should_transmit(pcm)
    }

    pub fn should_transmit(&self, pcm: &[f32]) -> bool {
        if !self.mic_enabled {
            return false;
        }
        match self.vad_mode {
            2 => true,
            0 => self.ptt_held,
            1 => frame_rms(pcm) >= vad_rms_threshold(self.vad_threshold),
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests {
    include!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/unit/audio__processing__mod__tests.rs"
    ));
}
