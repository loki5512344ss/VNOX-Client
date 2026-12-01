use super::{AudioFrame, MediaMixer, MicrophoneTap};

#[test]
fn mute_clears_microphone_and_mixer_queues_remain_bounded() {
    let tap = MicrophoneTap::default();
    tap.push(&[0.5; 960]);
    assert!(tap.pop().is_none());
    tap.enable(true);
    tap.push(&[0.5; 960]);
    assert!(tap.pop().is_some());
    tap.push(&[0.5; 960]);
    tap.enable(false);
    tap.enable(true);
    assert!(tap.pop().is_none());
    let mixer = MediaMixer::new(48_000);
    for _ in 0..100 {
        mixer
            .push(
                "fixture",
                AudioFrame {
                    samples: vec![0.1; 1920],
                    rate: 48_000,
                    channels: 2,
                },
            )
            .expect("valid PCM");
    }
    assert_eq!(mixer.queues.lock().expect("queue")["fixture"].len(), 24_000);
    mixer.clear();
    assert!(mixer.queues.lock().expect("queue").is_empty());
}
