
use super::{AudioChoice, CaptureOptions, VideoFrame};

#[test]
fn preview_defaults_to_no_audio_and_rejects_unbounded_frames() {
    assert_eq!(CaptureOptions::default().audio, AudioChoice::Disabled);
    assert!(
        CaptureOptions {
            max_width: u32::MAX,
            ..Default::default()
        }
        .validate()
        .is_err()
    );
    assert!(
        VideoFrame {
            width: u32::MAX,
            height: u32::MAX,
            rgba: vec![],
            timestamp_ns: None
        }
        .validate()
        .is_err()
    );
}
