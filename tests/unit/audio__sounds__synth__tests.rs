
use super::{A5, OPUS_RATE, PEAK, SoundEvent, motif, note, render, render_motif, sample_count};

const ALL: [SoundEvent; 13] = [
    SoundEvent::VoiceJoined,
    SoundEvent::VoiceLeft,
    SoundEvent::PeerJoined,
    SoundEvent::PeerLeft,
    SoundEvent::Message,
    SoundEvent::Mention,
    SoundEvent::MicMuted,
    SoundEvent::MicUnmuted,
    SoundEvent::Deafened,
    SoundEvent::Undeafened,
    SoundEvent::Connected,
    SoundEvent::ConnectionLost,
    SoundEvent::Error,
];

#[test]
fn every_event_has_a_short_bounded_nonsilent_sound() {
    for event in ALL {
        let samples = render(event);
        assert!(!samples.is_empty(), "{event:?}");
        // Under 0.8 s and within the peak ceiling.
        assert!(samples.len() < OPUS_RATE as usize * 8 / 10, "{event:?}");
        let peak = samples.iter().fold(0.0f32, |p, s| p.max(s.abs()));
        assert!(peak > 0.3 && peak <= PEAK + 1e-4, "{event:?} peak {peak}");
        assert!(samples.iter().all(|s| s.is_finite()));
    }
}

#[test]
fn sounds_start_and_end_at_zero_so_they_cannot_click() {
    for event in ALL {
        let samples = render(event);
        assert!(samples[0].abs() < 1e-3, "{event:?} start");
        assert!(samples[samples.len() - 1].abs() < 1e-3, "{event:?} end");
    }
}

#[test]
fn join_motifs_rise_and_leave_motifs_fall() {
    let rises = |event| {
        let m = motif(event);
        m[m.len() - 1].hz > m[0].hz
    };
    assert!(rises(SoundEvent::VoiceJoined));
    assert!(!rises(SoundEvent::VoiceLeft));
    assert!(rises(SoundEvent::PeerJoined));
    assert!(!rises(SoundEvent::PeerLeft));
    assert!(rises(SoundEvent::MicUnmuted));
    assert!(!rises(SoundEvent::MicMuted));
    assert!(rises(SoundEvent::Undeafened));
    assert!(!rises(SoundEvent::Deafened));
}

#[test]
fn rendered_tone_has_the_requested_pitch() {
    let samples = render_motif(&[note(A5, 0.0, 300.0, 1.0)]);
    // Count rising zero crossings in the stable part of the note.
    let window = &samples[sample_count(40.0)..sample_count(240.0)];
    let crossings = window
        .windows(2)
        .filter(|w| w[0] <= 0.0 && w[1] > 0.0)
        .count();
    let seconds = window.len() as f32 / OPUS_RATE as f32;
    let measured = crossings as f32 / seconds;
    assert!((measured - A5).abs() < 25.0, "measured {measured} Hz");
}

#[test]
fn empty_motif_renders_silence_without_panicking() {
    assert!(render_motif(&[]).iter().all(|s| *s == 0.0));
}
