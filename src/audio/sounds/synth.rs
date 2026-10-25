//! Tone generator for the notification sounds.
//!
//! Every sound is a short motif of soft bell-like notes: a sine with two quiet harmonics, a
//! 6 ms attack, an exponential decay and a final fade to zero, so playback never clicks.
//! Rising motifs mean "arrived or enabled", falling motifs mean "left or disabled".
//! The output is mono 48 kHz f32 with a peak of 0.5 before the user volume is applied.

use std::collections::HashMap;
use std::f32::consts::TAU;
use std::sync::OnceLock;

use super::SoundEvent;
use crate::audio::config::OPUS_RATE;

const ATTACK_MS: f32 = 6.0;
const RELEASE_MS: f32 = 12.0;
const PEAK: f32 = 0.5;

/// One note of a motif.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Note {
    pub hz: f32,
    pub start_ms: f32,
    pub duration_ms: f32,
    pub amplitude: f32,
}

const fn note(hz: f32, start_ms: f32, duration_ms: f32, amplitude: f32) -> Note {
    Note {
        hz,
        start_ms,
        duration_ms,
        amplitude,
    }
}

// Pitches in Hz (equal temperament, A4 = 440).
const C5: f32 = 523.25;
const E5: f32 = 659.25;
const G5: f32 = 783.99;
const A5: f32 = 880.0;
const B5: f32 = 987.77;
const C6: f32 = 1046.5;
const E6: f32 = 1318.5;
const A4: f32 = 440.0;
const E4: f32 = 329.63;
const D4: f32 = 293.66;

/// The motif for an event.
pub fn motif(event: SoundEvent) -> Vec<Note> {
    match event {
        SoundEvent::VoiceJoined => vec![note(C5, 0.0, 170.0, 0.9), note(G5, 110.0, 260.0, 1.0)],
        SoundEvent::VoiceLeft => vec![note(G5, 0.0, 170.0, 0.9), note(C5, 110.0, 260.0, 1.0)],
        SoundEvent::PeerJoined => vec![note(E5, 0.0, 110.0, 0.55), note(A5, 80.0, 190.0, 0.6)],
        SoundEvent::PeerLeft => vec![note(A5, 0.0, 110.0, 0.55), note(E5, 80.0, 190.0, 0.6)],
        SoundEvent::Message => vec![note(B5, 0.0, 230.0, 0.7)],
        SoundEvent::Mention => vec![
            note(E6, 0.0, 120.0, 0.9),
            note(B5, 100.0, 120.0, 0.8),
            note(E6, 200.0, 280.0, 1.0),
        ],
        SoundEvent::MicMuted => vec![note(A5, 0.0, 70.0, 0.6), note(E5, 60.0, 110.0, 0.6)],
        SoundEvent::MicUnmuted => vec![note(E5, 0.0, 70.0, 0.6), note(A5, 60.0, 110.0, 0.6)],
        SoundEvent::Deafened => vec![
            note(G5, 0.0, 80.0, 0.6),
            note(E5, 70.0, 80.0, 0.6),
            note(C5, 140.0, 140.0, 0.6),
        ],
        SoundEvent::Undeafened => vec![
            note(C5, 0.0, 80.0, 0.6),
            note(E5, 70.0, 80.0, 0.6),
            note(G5, 140.0, 140.0, 0.6),
        ],
        SoundEvent::Connected => vec![
            note(C5, 0.0, 120.0, 0.7),
            note(E5, 90.0, 120.0, 0.7),
            note(C6, 180.0, 300.0, 0.8),
        ],
        SoundEvent::ConnectionLost => vec![note(A4, 0.0, 160.0, 0.8), note(E4, 130.0, 320.0, 0.8)],
        SoundEvent::Error => vec![note(E4, 0.0, 120.0, 0.9), note(D4, 150.0, 220.0, 0.9)],
    }
}

fn sample_count(ms: f32) -> usize {
    (ms * OPUS_RATE as f32 / 1000.0).round() as usize
}

/// Renders a motif to mono 48 kHz samples with a peak of [`PEAK`].
pub fn render_motif(notes: &[Note]) -> Vec<f32> {
    let total_ms = notes
        .iter()
        .map(|n| n.start_ms + n.duration_ms)
        .fold(0.0f32, f32::max);
    // A short silent tail keeps the last release inside the buffer.
    let mut out = vec![0.0f32; sample_count(total_ms) + sample_count(RELEASE_MS)];
    let rate = OPUS_RATE as f32;
    for n in notes {
        let start = sample_count(n.start_ms);
        let length = sample_count(n.duration_ms);
        let attack = sample_count(ATTACK_MS).max(1);
        let release = sample_count(RELEASE_MS).max(1).min(length);
        let tau = n.duration_ms / 1000.0 * 0.4;
        for i in 0..length {
            let t = i as f32 / rate;
            let phase = TAU * n.hz * t;
            let tone = phase.sin() + 0.25 * (2.0 * phase).sin() + 0.08 * (3.0 * phase).sin();
            let mut envelope = (-t / tau).exp();
            if i < attack {
                envelope *= i as f32 / attack as f32;
            }
            if i + release > length {
                envelope *= (length - i) as f32 / release as f32;
            }
            if let Some(slot) = out.get_mut(start + i) {
                *slot += tone * envelope * n.amplitude;
            }
        }
    }
    let peak = out.iter().fold(0.0f32, |p, s| p.max(s.abs()));
    if peak > 0.0 {
        let scale = PEAK / peak;
        for s in &mut out {
            *s *= scale;
        }
    }
    out
}

/// Cached rendering of an event's sound.
pub fn render(event: SoundEvent) -> &'static [f32] {
    static CACHE: OnceLock<HashMap<SoundEvent, Vec<f32>>> = OnceLock::new();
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
    CACHE
        .get_or_init(|| {
            ALL.iter()
                .map(|&event| (event, render_motif(&motif(event))))
                .collect()
        })
        .get(&event)
        .map(Vec::as_slice)
        .unwrap_or(&[])
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
