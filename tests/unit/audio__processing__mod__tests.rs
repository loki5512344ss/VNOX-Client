
use super::{TransmitGate, VAD_HANGOVER_MS, VAD_MIN_THRESHOLD, VoiceActivity, vad_rms_threshold};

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
