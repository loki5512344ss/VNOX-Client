//! Plays a notification sound without blocking the UI thread.
//!
//! In a voice room the sound is mixed into the already open playback stream. Otherwise a
//! short-lived stream is opened on the selected output device in its own thread and closed
//! when the sound ends. A small cap on concurrent streams keeps a burst of events from
//! piling up devices.

use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};
use std::time::Duration;

use anyhow::{Context, Result, anyhow};
use cpal::traits::{DeviceTrait, StreamTrait};
use tracing::warn;

use super::{SoundEvent, synth};
use crate::audio::{
    AudioPipeline,
    config::{AudioConfig, OPUS_RATE, resample_rate},
    devices,
};

const MAX_CONCURRENT_STREAMS: usize = 2;
/// Silence appended after the sound so the device drains before the stream is dropped.
const TAIL: Duration = Duration::from_millis(80);

/// Fire-and-forget sound playback.
#[derive(Clone, Default)]
pub struct SoundPlayer {
    active_streams: Arc<AtomicUsize>,
}

impl SoundPlayer {
    /// Plays `event` at `gain` (0.0 to 1.0). With a running `pipeline` the sound joins its
    /// stream; otherwise a short stream is opened on `output_device_id` (empty is the default).
    pub fn play(
        &self,
        event: SoundEvent,
        gain: f32,
        pipeline: Option<&AudioPipeline>,
        output_device_id: &str,
    ) {
        let samples = scaled(synth::render(event), gain);
        if let Some(pipeline) = pipeline {
            pipeline.play_effect(&samples);
            return;
        }
        if self.active_streams.fetch_add(1, Ordering::AcqRel) >= MAX_CONCURRENT_STREAMS {
            self.active_streams.fetch_sub(1, Ordering::AcqRel);
            return;
        }
        let counter = self.active_streams.clone();
        let device_id = output_device_id.to_string();
        let spawned = std::thread::Builder::new()
            .name("vnox-sound".into())
            .spawn(move || {
                if let Err(error) = play_once(&samples, &device_id) {
                    warn!(%error, "cannot play notification sound");
                }
                counter.fetch_sub(1, Ordering::AcqRel);
            });
        if let Err(error) = spawned {
            self.active_streams.fetch_sub(1, Ordering::AcqRel);
            warn!(%error, "cannot start the sound thread");
        }
    }
}

fn scaled(samples: &[f32], gain: f32) -> Vec<f32> {
    let gain = gain.clamp(0.0, 1.0);
    samples.iter().map(|s| s * gain).collect()
}

/// Converts mono 48 kHz samples to an interleaved buffer for the device format.
pub(crate) fn to_device_buffer(mono_48k: &[f32], device_rate: u32, channels: usize) -> Vec<f32> {
    let mono = if device_rate == OPUS_RATE {
        mono_48k.to_vec()
    } else {
        resample_rate(mono_48k, OPUS_RATE, device_rate)
    };
    let channels = channels.max(1);
    let mut out = Vec::with_capacity(mono.len() * channels);
    for sample in mono {
        out.extend(std::iter::repeat_n(sample, channels));
    }
    out
}

fn play_once(mono_48k: &[f32], device_id: &str) -> Result<()> {
    let device = devices::open_output(device_id)?;
    let config = AudioConfig::find(&device, false)?;
    let channels = usize::from(config.stream.channels);
    let buffer = to_device_buffer(mono_48k, config.sample_rate, channels);
    let duration =
        Duration::from_secs_f32(buffer.len() as f32 / channels as f32 / config.sample_rate as f32)
            + TAIL;
    let mut position = 0usize;
    let stream = device
        .build_output_stream(
            config.stream,
            move |out: &mut [f32], _| {
                let n = out.len().min(buffer.len().saturating_sub(position));
                out[..n].copy_from_slice(&buffer[position..position + n]);
                out[n..].fill(0.0);
                position += n;
            },
            |error| warn!(%error, "notification sound stream"),
            None,
        )
        .map_err(|e| anyhow!("{e}"))
        .context("cannot open the sound stream")?;
    stream.play().context("cannot start the sound stream")?;
    std::thread::sleep(duration);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn device_buffer_duplicates_mono_across_channels() {
        let buffer = to_device_buffer(&[0.1, 0.2], OPUS_RATE, 2);
        assert_eq!(buffer, vec![0.1, 0.1, 0.2, 0.2]);
    }

    #[test]
    fn device_buffer_resamples_to_the_device_rate() {
        let buffer = to_device_buffer(&vec![0.5; 4800], 24_000, 1);
        assert_eq!(buffer.len(), 2400);
    }

    #[test]
    fn gain_scales_and_clamps() {
        assert_eq!(scaled(&[0.5, -0.5], 0.5), vec![0.25, -0.25]);
        assert_eq!(scaled(&[0.5], 7.0), vec![0.5]);
        assert_eq!(scaled(&[0.5], -1.0), vec![0.0]);
    }

    #[test]
    fn concurrent_one_shot_streams_are_capped() {
        let player = SoundPlayer::default();
        player
            .active_streams
            .store(MAX_CONCURRENT_STREAMS, Ordering::SeqCst);
        // Over the cap the call returns immediately and leaves the counter unchanged.
        player.play(SoundEvent::Message, 1.0, None, "");
        assert_eq!(
            player.active_streams.load(Ordering::SeqCst),
            MAX_CONCURRENT_STREAMS
        );
    }
}
