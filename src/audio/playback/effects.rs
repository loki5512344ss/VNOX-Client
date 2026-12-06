//! Short notification sounds mixed into the already open playback stream.
//!
//! No extra device is opened while a voice room is active, so effects follow the selected
//! output device and cannot conflict with exclusive hardware access. The audio callback only
//! pops samples with `try_lock`; it never waits for the UI thread.

use std::{
    collections::VecDeque,
    sync::{Arc, Mutex},
};

use crate::audio::processing::config::{OPUS_RATE, resample_rate};

/// Longest backlog of queued effect audio (two seconds) so a burst cannot grow without bound.
const MAX_SECONDS: usize = 2;

#[derive(Clone)]
pub struct EffectQueue {
    samples: Arc<Mutex<VecDeque<f32>>>,
    device_rate: u32,
}

impl EffectQueue {
    pub(in crate::audio) fn new(device_rate: u32) -> Self {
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

    pub(in crate::audio) fn clear(&self) {
        if let Ok(mut queue) = self.samples.lock() {
            queue.clear();
        }
    }
}

#[cfg(test)]
mod tests {
    include!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/unit/audio__pipeline__effects__tests.rs"
    ));
}
