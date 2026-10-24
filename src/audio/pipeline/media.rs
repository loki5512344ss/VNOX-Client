//! Bounded broadcast PCM taps. No extra microphone or output device is opened.
use crate::media::AudioFrame;
use std::{
    collections::{HashMap, VecDeque},
    sync::{Arc, Mutex},
};

#[derive(Clone)]
pub struct MediaMixer {
    pub(super) queues: Arc<Mutex<HashMap<String, VecDeque<[f32; 2]>>>>,
    rate: u32,
}
impl MediaMixer {
    pub(super) fn new(rate: u32) -> Self {
        Self {
            queues: Arc::default(),
            rate,
        }
    }
    pub fn push(&self, key: &str, frame: AudioFrame) -> Result<(), String> {
        frame.validate()?;
        if key.len() > 128 {
            return Err("Invalid broadcast mixer source".into());
        }
        let channels = usize::from(frame.channels);
        let left: Vec<f32> = frame
            .samples
            .chunks(channels)
            .map(|frame| frame[0])
            .collect();
        let right: Vec<f32> = frame
            .samples
            .chunks(channels)
            .map(|frame| frame[channels - 1])
            .collect();
        let (left, right) = if self.rate == frame.rate {
            (left, right)
        } else {
            (
                crate::audio::config::resample_rate(&left, frame.rate, self.rate),
                crate::audio::config::resample_rate(&right, frame.rate, self.rate),
            )
        };
        let samples = left
            .into_iter()
            .zip(right)
            .map(|(left, right)| [left, right]);
        let mut queues = self
            .queues
            .lock()
            .map_err(|_| "Broadcast mixer unavailable")?;
        if queues.len() >= 8 && !queues.contains_key(key) {
            return Err("Too many broadcast audio sources".into());
        }
        let queue = queues.entry(key.into()).or_default();
        let limit = self.rate as usize / 2;
        queue.extend(samples);
        if queue.len() > limit {
            let excess = queue.len() - limit;
            queue.drain(..excess);
        }
        Ok(())
    }
    pub fn clear(&self) {
        if let Ok(mut queues) = self.queues.lock() {
            queues.clear();
        }
    }
    pub fn remove(&self, key: &str) {
        if let Ok(mut queues) = self.queues.lock() {
            queues.remove(key);
        }
    }
}

#[derive(Clone, Default)]
pub(super) struct MicrophoneTap(Arc<Mutex<TapState>>);
#[derive(Default)]
struct TapState {
    enabled: bool,
    queue: VecDeque<AudioFrame>,
}
impl MicrophoneTap {
    pub fn enable(&self, enabled: bool) {
        if let Ok(mut state) = self.0.lock() {
            if state.enabled != enabled {
                state.queue.clear();
            }
            state.enabled = enabled;
        }
    }
    pub fn push(&self, samples: &[f32]) {
        if let Ok(mut state) = self.0.lock()
            && state.enabled
        {
            if state.queue.len() == 8 {
                state.queue.pop_front();
            }
            state.queue.push_back(AudioFrame {
                samples: samples.to_vec(),
                rate: 48_000,
                channels: 1,
            });
        }
    }
    pub fn pop(&self) -> Option<AudioFrame> {
        let mut state = self.0.lock().ok()?;
        if state.enabled {
            state.queue.pop_front()
        } else {
            state.queue.clear();
            None
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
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
}
