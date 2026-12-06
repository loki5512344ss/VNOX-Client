use super::{
    buffering::{CAPACITY, FRAME, InputResampler, MonitorQueue, Playback},
    runtime::Shared,
};
use crate::audio::{
    DenoiseState,
    capture::devices,
    processing::config::{AudioConfig, OPUS_RATE},
};
use anyhow::{Context, Result};
use cpal::traits::{DeviceTrait, StreamTrait};
use std::{
    sync::{Arc, atomic::Ordering},
    time::{Duration, Instant},
};

pub(super) fn monitor(input: &str, output: &str, shared: &Arc<Shared>) -> Result<()> {
    let microphone = devices::open_input(input)?;
    let speakers = devices::open_output(output)?;
    let streams = build_streams(&microphone, &speakers, shared, true).or_else(|error| {
        tracing::warn!(%error, "low-latency monitor configuration unavailable; retrying device defaults");
        build_streams(&microphone, &speakers, shared, false)
    })?;
    if shared.stopped.load(Ordering::Acquire) {
        return Ok(());
    }
    streams.1.play()?;
    streams.0.play()?;
    let deadline = Instant::now() + Duration::from_secs(30);
    while !shared.stopped.load(Ordering::Acquire) && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(10));
    }
    Ok(())
}

fn request_small_buffer(
    device: &cpal::Device,
    config: &mut AudioConfig,
    input: bool,
) -> Result<()> {
    let ranges: Vec<_> = if input {
        device.supported_input_configs()?.collect()
    } else {
        device.supported_output_configs()?.collect()
    };
    if let Some(range) = ranges.iter().find(|range| {
        range.sample_format() == cpal::SampleFormat::F32
            && range.channels() == config.stream.channels
            && range.min_sample_rate() <= config.sample_rate
            && range.max_sample_rate() >= config.sample_rate
    }) && let cpal::SupportedBufferSize::Range { min, max } = *range.buffer_size()
    {
        config.stream.buffer_size = cpal::BufferSize::Fixed(
            (config.sample_rate / 200).clamp(min.max(1), max.max(min).max(1)),
        );
    }
    Ok(())
}

fn build_streams(
    microphone: &cpal::Device,
    speakers: &cpal::Device,
    shared: &Arc<Shared>,
    small_buffers: bool,
) -> Result<(cpal::Stream, cpal::Stream)> {
    let mut capture = AudioConfig::find(microphone, true)?;
    let mut playback = AudioConfig::find(speakers, false)?;
    if small_buffers {
        request_small_buffer(microphone, &mut capture, true)?;
        request_small_buffer(speakers, &mut playback, false)?;
    }
    tracing::info!(input_buffer = ?capture.stream.buffer_size, output_buffer = ?playback.stream.buffer_size, "local monitor requested callback buffers (not measured round-trip latency)");
    let input_channels = capture.stream.channels as usize;
    let output_channels = playback.stream.channels as usize;
    let output_rate = playback.sample_rate;
    let queue = Arc::new(MonitorQueue::new(CAPACITY));
    let captured = queue.clone();
    let metrics = shared.clone();
    let capture_error = shared.clone();
    let output_error = shared.clone();
    let monitor_volume = shared.clone();
    let mut denoise = DenoiseState::new()?;
    let mut resampler = InputResampler::new(capture.sample_rate, OPUS_RATE);
    let mut pending = [0.0; FRAME];
    let mut pending_len = 0;
    let input_stream = microphone
        .build_input_stream(
            capture.stream,
            move |data: &[f32], _| {
                if metrics.stopped.load(Ordering::Acquire) {
                    return;
                }
                for channels in data.chunks_exact(input_channels) {
                    let mono = channels
                        .iter()
                        .copied()
                        .filter(|sample| sample.is_finite())
                        .sum::<f32>()
                        / input_channels as f32;
                    resampler.sample(mono.clamp(-1.0, 1.0), |sample| {
                        pending[pending_len] = sample;
                        pending_len += 1;
                        if pending_len == FRAME {
                            if metrics.denoise.load(Ordering::Relaxed) {
                                denoise.process(&mut pending);
                            }
                            let peak = pending
                                .iter()
                                .fold(0.0_f32, |peak, sample| peak.max(sample.abs()))
                                .clamp(0.0, 1.0);
                            metrics.peak.fetch_max(peak.to_bits(), Ordering::Relaxed);
                            for sample in pending {
                                captured.push(sample);
                            }
                            pending_len = 0;
                        }
                    });
                }
            },
            move |error| {
                if let Ok(mut slot) = capture_error.error.lock() {
                    *slot = Some(error.to_string());
                }
                capture_error.stopped.store(true, Ordering::Release);
            },
            None,
        )
        .context("cannot open microphone for local test")?;
    let mut reader = Playback::default();
    let output_stream = speakers
        .build_output_stream(
            playback.stream,
            move |data: &mut [f32], _| {
                if monitor_volume.stopped.load(Ordering::Acquire) {
                    data.fill(0.0);
                    return;
                }
                let volume = f32::from_bits(monitor_volume.volume.load(Ordering::Relaxed));
                reader.render(&queue, data, output_channels, output_rate, volume);
            },
            move |error| {
                if let Ok(mut slot) = output_error.error.lock() {
                    *slot = Some(error.to_string());
                }
                output_error.stopped.store(true, Ordering::Release);
            },
            None,
        )
        .context("cannot open output for local test")?;
    Ok((input_stream, output_stream))
}
