
use super::{AudioStage, Diagnostics};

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
