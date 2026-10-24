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
    use super::*;

    fn loud_frame() -> Vec<f32> {
        vec![0.25f32; 960]
    }

    fn quiet_frame() -> Vec<f32> {
        vec![0.0001f32; 960]
    }

    #[test]
    fn mic_disabled_blocks() {
        let gate = TransmitGate {
            mic_enabled: false,
            vad_mode: 2,
            ..Default::default()
        };
        assert!(!gate.should_transmit(&loud_frame()));
    }

    #[test]
    fn always_on_when_mic_enabled() {
        let gate = TransmitGate {
            vad_mode: 2,
            ..Default::default()
        };
        assert!(gate.should_transmit(&quiet_frame()));
    }

    #[test]
    fn ptt_requires_held() {
        let mut gate = TransmitGate {
            vad_mode: 0,
            ptt_held: false,
            ..Default::default()
        };
        assert!(!gate.should_transmit(&loud_frame()));
        gate.ptt_held = true;
        assert!(gate.should_transmit(&loud_frame()));
    }

    #[test]
    fn detector_adapts_to_a_quiet_microphone() {
        let mut vad = VoiceActivity::default();
        // Room tone at 0.0005 RMS for one second lets the floor settle.
        for _ in 0..50 {
            vad.update(0.0005, 0.02, 20);
        }
        assert!(vad.threshold(0.02) <= VAD_MIN_THRESHOLD + 1e-6);
        // Quiet speech at 0.008 RMS would never pass a fixed 0.05 threshold.
        assert!(vad.update(0.008, 0.02, 20));
    }

    #[test]
    fn detector_never_exceeds_the_user_ceiling() {
        let mut vad = VoiceActivity::default();
        for _ in 0..2000 {
            vad.update(0.5, 0.02, 20);
        }
        assert!(vad.threshold(0.02) <= 0.02 + 1e-6);
    }

    #[test]
    fn detector_keeps_transmitting_through_the_hangover_then_stops() {
        let mut vad = VoiceActivity::default();
        for _ in 0..20 {
            vad.update(0.0003, 0.02, 20);
        }
        assert!(vad.update(0.05, 0.02, 20));
        let mut open_frames = 0;
        while vad.update(0.0003, 0.02, 20) {
            open_frames += 1;
            assert!(open_frames < 100);
        }
        assert_eq!(open_frames, (VAD_HANGOVER_MS / 20) as usize);
    }

    #[test]
    fn default_gate_uses_voice_activation_with_a_sane_ceiling() {
        let gate = TransmitGate::default();
        assert_eq!(gate.vad_mode, 1);
        // The ceiling must be low enough for ordinary speech levels.
        assert!(vad_rms_threshold(gate.vad_threshold) < 0.03);
    }

    #[test]
    fn decide_gates_voice_activation_by_mic_state_and_mode() {
        let mut vad = VoiceActivity::default();
        let loud = loud_frame();
        let gate = TransmitGate {
            vad_mode: 1,
            ..Default::default()
        };
        assert!(gate.decide(&loud, &mut vad, 20));
        let muted = TransmitGate {
            mic_enabled: false,
            vad_mode: 1,
            ..Default::default()
        };
        assert!(!muted.decide(&loud, &mut vad, 20));
        let ptt = TransmitGate {
            vad_mode: 0,
            ..Default::default()
        };
        assert!(!ptt.decide(&loud, &mut vad, 20));
    }

    #[test]
    fn vad_uses_threshold() {
        let gate = TransmitGate {
            vad_mode: 1,
            vad_threshold: 40.0,
            ..Default::default()
        };
        assert!(!gate.should_transmit(&quiet_frame()));
        assert!(gate.should_transmit(&loud_frame()));
    }
}
