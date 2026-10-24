//! Short notification sounds mixed into the already open playback stream.
//!
//! No extra device is opened while a voice room is active, so effects follow the selected
//! output device and cannot conflict with exclusive hardware access. The audio callback only
//! pops samples with `try_lock`; it never waits for the UI thread.

use std::{
    collections::VecDeque,
    sync::{Arc, Mutex},
};

use crate::audio::config::{OPUS_RATE, resample_rate};

/// Longest backlog of queued effect audio (two seconds) so a burst cannot grow without bound.
const MAX_SECONDS: usize = 2;

#[derive(Clone)]
pub struct EffectQueue {
    samples: Arc<Mutex<VecDeque<f32>>>,
    device_rate: u32,
}

impl EffectQueue {
    pub(super) fn new(device_rate: u32) -> Self {
        Self {
            samples: Arc::default(),
            device_rate,
        }
    }

    /// Mixes a mono 48 kHz buffer (volume already applied) on top of what is still queued.
    pub fn push(&self, mono_48k: &[f32]) {
        let converted = if self.device_rate == OPUS_RATE {
            mono_48k.to_vec()
        } else {
            resample_rate(mono_48k, OPUS_RATE, self.device_rate)
        };
        let limit = self.device_rate as usize * MAX_SECONDS;
        let Ok(mut queue) = self.samples.lock() else {
            return;
        };
        for (index, sample) in converted.into_iter().take(limit).enumerate() {
            if let Some(existing) = queue.get_mut(index) {
                *existing += sample;
            } else {
                queue.push_back(sample);
            }
        }
    }

    /// Adds queued effect samples to an interleaved output buffer.
    pub(super) fn mix_into(&self, out: &mut [f32], channels: usize) {
        let Ok(mut queue) = self.samples.try_lock() else {
            return;
        };
        if queue.is_empty() || channels == 0 {
            return;
        }
        for frame in out.chunks_mut(channels) {
            let Some(sample) = queue.pop_front() else {
                break;
            };
            for value in frame {
                *value = (*value + sample).clamp(-1.0, 1.0);
            }
        }
    }

    pub(super) fn clear(&self) {
        if let Ok(mut queue) = self.samples.lock() {
            queue.clear();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
