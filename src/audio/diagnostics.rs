//! Shared audio health: failures raised on capture and playback threads must reach the UI.
//!
//! Earlier versions only logged such failures (`tracing::error!` on a detached thread), so a
//! microphone that could not be opened still showed a connected voice room with no sound. The
//! threads now report into [`Diagnostics`]; the UI polls it and shows the message.

use std::sync::{
    Mutex,
    atomic::{AtomicU32, AtomicU64, Ordering},
};

/// Which half of the audio pipeline raised an issue.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AudioStage {
    Capture,
    Playback,
}

/// One reportable audio problem.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AudioIssue {
    pub stage: AudioStage,
    pub message: String,
    /// The stage cannot continue (stream not built, thread ended).
    pub fatal: bool,
}

/// Counters for support logs: where in the chain did the signal stop?
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct AudioStats {
    pub captured_frames: u64,
    pub transmitted_frames: u64,
    pub received_packets: u64,
    pub decoded_frames: u64,
    /// Loudest input sample seen since the last snapshot, 0.0 to 1.0.
    pub input_peak: f32,
}

#[derive(Default)]
struct Failures {
    capture: bool,
    playback: bool,
}

/// Thread-safe sink for issues and counters, shared by the pipeline threads.
#[derive(Default)]
pub struct Diagnostics {
    issues: Mutex<Vec<AudioIssue>>,
    failed: Mutex<Failures>,
    last_message: Mutex<Option<(AudioStage, String)>>,
    captured_frames: AtomicU64,
    transmitted_frames: AtomicU64,
    received_packets: AtomicU64,
    decoded_frames: AtomicU64,
    input_peak_bits: AtomicU32,
}

impl Diagnostics {
    /// Records an issue (and logs it). Identical consecutive reports from one stage are
    /// collapsed so a failing device callback cannot flood the UI.
    pub fn report(&self, stage: AudioStage, fatal: bool, message: impl Into<String>) {
        let message = message.into();
        if fatal && let Ok(mut failed) = self.failed.lock() {
            match stage {
                AudioStage::Capture => failed.capture = true,
                AudioStage::Playback => failed.playback = true,
            }
        }
        if let Ok(mut last) = self.last_message.lock() {
            if last
                .as_ref()
                .is_some_and(|(s, m)| *s == stage && *m == message)
            {
                return;
            }
            *last = Some((stage, message.clone()));
        }
        tracing::error!(?stage, fatal, "audio: {message}");
        if let Ok(mut issues) = self.issues.lock() {
            if issues.len() >= 16 {
                issues.remove(0);
            }
            issues.push(AudioIssue {
                stage,
                message,
                fatal,
            });
        }
    }

    /// Drains the issues reported since the last call.
    pub fn take_issues(&self) -> Vec<AudioIssue> {
        self.issues
            .lock()
            .map(|mut issues| std::mem::take(&mut *issues))
            .unwrap_or_default()
    }

    /// True when neither capture nor playback is working any more.
    pub fn all_failed(&self) -> bool {
        self.failed
            .lock()
            .map(|failed| failed.capture && failed.playback)
            .unwrap_or(false)
    }

    pub fn count_captured(&self, peak: f32) {
        self.captured_frames.fetch_add(1, Ordering::Relaxed);
        let mut current = self.input_peak_bits.load(Ordering::Relaxed);
        while peak > f32::from_bits(current) {
            match self.input_peak_bits.compare_exchange_weak(
                current,
                peak.to_bits(),
                Ordering::Relaxed,
                Ordering::Relaxed,
            ) {
                Ok(_) => break,
                Err(actual) => current = actual,
            }
        }
    }

    pub fn count_transmitted(&self) {
        self.transmitted_frames.fetch_add(1, Ordering::Relaxed);
    }

    pub fn count_received(&self) {
        self.received_packets.fetch_add(1, Ordering::Relaxed);
    }

    pub fn count_decoded(&self) {
        self.decoded_frames.fetch_add(1, Ordering::Relaxed);
    }

    /// Current counters; the input peak is reset so each snapshot covers one interval.
    pub fn snapshot(&self) -> AudioStats {
        AudioStats {
            captured_frames: self.captured_frames.load(Ordering::Relaxed),
            transmitted_frames: self.transmitted_frames.load(Ordering::Relaxed),
            received_packets: self.received_packets.load(Ordering::Relaxed),
            decoded_frames: self.decoded_frames.load(Ordering::Relaxed),
            input_peak: f32::from_bits(self.input_peak_bits.swap(0, Ordering::Relaxed)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn issues_are_delivered_once_and_duplicates_collapse() {
        let diag = Diagnostics::default();
        diag.report(AudioStage::Capture, true, "no microphone");
        diag.report(AudioStage::Capture, true, "no microphone");
        diag.report(AudioStage::Playback, false, "xrun");
        let issues = diag.take_issues();
        assert_eq!(issues.len(), 2);
        assert_eq!(issues[0].stage, AudioStage::Capture);
        assert!(issues[0].fatal);
        assert!(diag.take_issues().is_empty());
    }

    #[test]
    fn all_failed_requires_both_stages_to_fail_fatally() {
        let diag = Diagnostics::default();
        diag.report(AudioStage::Capture, true, "a");
        assert!(!diag.all_failed());
        diag.report(AudioStage::Playback, false, "b");
        assert!(!diag.all_failed());
        diag.report(AudioStage::Playback, true, "c");
        assert!(diag.all_failed());
    }

    #[test]
    fn snapshot_reports_counters_and_resets_the_peak() {
        let diag = Diagnostics::default();
        diag.count_captured(0.2);
        diag.count_captured(0.5);
        diag.count_captured(0.1);
        diag.count_transmitted();
        diag.count_received();
        diag.count_decoded();
        let first = diag.snapshot();
        assert_eq!(first.captured_frames, 3);
        assert_eq!(first.transmitted_frames, 1);
        assert_eq!(first.received_packets, 1);
        assert_eq!(first.decoded_frames, 1);
        assert!((first.input_peak - 0.5).abs() < f32::EPSILON);
        assert_eq!(diag.snapshot().input_peak, 0.0);
    }

    #[test]
    fn issue_queue_is_bounded() {
        let diag = Diagnostics::default();
        for i in 0..40 {
            diag.report(AudioStage::Playback, false, format!("e{i}"));
        }
        assert_eq!(diag.take_issues().len(), 16);
    }
}
