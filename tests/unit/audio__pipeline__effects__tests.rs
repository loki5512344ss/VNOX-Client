
use super::{EffectQueue, MAX_SECONDS};

#[test]
fn effects_play_once_on_every_channel_and_then_stop() {
    let queue = EffectQueue::new(48_000);
    queue.push(&[0.5, 0.25]);
    let mut out = [0.0f32; 8];
    queue.mix_into(&mut out, 2);
    assert_eq!(out, [0.5, 0.5, 0.25, 0.25, 0.0, 0.0, 0.0, 0.0]);
    let mut again = [0.0f32; 4];
    queue.mix_into(&mut again, 2);
    assert_eq!(again, [0.0; 4]);
}

#[test]
fn overlapping_effects_add_and_the_output_is_clamped() {
    let queue = EffectQueue::new(48_000);
    queue.push(&[0.4, 0.4]);
    queue.push(&[0.4, 0.4, 0.4]);
    let mut out = [0.9f32; 3];
    queue.mix_into(&mut out, 1);
    assert_eq!(out, [1.0, 1.0, 1.0]);
}

#[test]
fn queue_is_bounded_and_resampled_to_the_device_rate() {
    let queue = EffectQueue::new(24_000);
    queue.push(&vec![0.1; 48_000]);
    let length = queue.samples.lock().unwrap().len();
    assert_eq!(length, 24_000);
    queue.clear();
    assert!(queue.samples.lock().unwrap().is_empty());
    queue.push(&vec![0.1; 48_000 * 10]);
    assert_eq!(queue.samples.lock().unwrap().len(), 24_000 * MAX_SECONDS);
}
