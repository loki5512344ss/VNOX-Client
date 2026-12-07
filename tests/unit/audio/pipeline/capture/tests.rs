use std::sync::Arc;

use super::{VoiceActivity, frame_samples_at, speech_indicator, with_capture_attempt};
use crate::audio::processing::config::start_voice_stream;

const FIXED_STREAM: cpal::StreamConfig = cpal::StreamConfig {
    channels: 1,
    sample_rate: 48_000,
    buffer_size: cpal::BufferSize::Fixed(960),
};

#[test]
fn failed_capture_attempt_samples_are_not_reused_by_retry() {
    let mut attempts = 0;
    let mut failed_callback_buffer = None;
    let (_, retry_buffer) = start_voice_stream(FIXED_STREAM, "capture", |_| {
        with_capture_attempt(|buffer| {
            attempts += 1;
            if attempts == 1 {
                buffer.lock().unwrap().extend_from_slice(&[0.25, 0.5]);
                failed_callback_buffer = Some(Arc::clone(&buffer));
                Err(anyhow::Error::new(cpal::Error::new(
                    cpal::ErrorKind::UnsupportedConfig,
                )))
            } else {
                Ok(())
            }
        })
    })
    .expect("the default-buffer retry starts");

    assert_eq!(attempts, 2);
    assert_eq!(
        *failed_callback_buffer.unwrap().lock().unwrap(),
        [0.25, 0.5]
    );
    assert!(retry_buffer.lock().unwrap().is_empty());
}

#[test]
fn open_microphone_silence_does_not_light_the_speaking_ring() {
    let mut detector = VoiceActivity::default();
    assert!(!speech_indicator(&[0.0; 960], true, &mut detector, 20));
    assert!(speech_indicator(&[0.1; 960], true, &mut detector, 20));
    assert!(!speech_indicator(&[0.1; 960], false, &mut detector, 20));
}

#[test]
fn frame_sizes_scale_with_ms() {
    assert_eq!(frame_samples_at(48_000, 10), 480);
    assert_eq!(frame_samples_at(48_000, 20), 960);
    assert_eq!(frame_samples_at(48_000, 40), 1920);
}
