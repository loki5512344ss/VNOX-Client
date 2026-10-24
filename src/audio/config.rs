use anyhow::{Result, anyhow};
use cpal::traits::DeviceTrait;
use cpal::{SampleFormat, StreamConfig, SupportedStreamConfigRange};
use tracing::info;

pub const OPUS_RATE: u32 = 48_000;
pub const FRAME_MS: u32 = 20;

/// Maps settings `packet_interval` index to frame duration in ms.
pub fn frame_ms_from_interval(interval: usize) -> u32 {
    match interval {
        0 => 10,
        1 => 20,
        _ => 40,
    }
}

/// Maps settings `jitter_size` index to playout delay in ms.
pub fn jitter_ms_from_setting(jitter_size: usize) -> u32 {
    match jitter_size {
        0 => 20,
        1 => 40,
        _ => 80,
    }
}

pub fn bitrate_bps_from_kbps(kbps: f32) -> u32 {
    (kbps.clamp(8.0, 512.0) * 1000.0) as u32
}

pub struct AudioConfig {
    pub stream: StreamConfig,
    pub sample_rate: u32,
}

impl AudioConfig {
    pub fn find(device: &cpal::Device, is_input: bool) -> Result<Self> {
        let ranges: Vec<_> = if is_input {
            device.supported_input_configs()?.collect()
        } else {
            device.supported_output_configs()?.collect()
        };

        // Streams are built with f32 callbacks, so only f32 configurations are usable.
        // Prefer 48 kHz (Opus native rate) with the fewest channels, mono first.
        let direction = if is_input { "in" } else { "out" };
        if let Some(range) = best_opus_range(&ranges) {
            let stream = range.with_sample_rate(OPUS_RATE).config();
            info!(
                "audio {direction}: {OPUS_RATE} Hz {}ch f32",
                stream.channels
            );
            return Ok(Self {
                stream,
                sample_rate: OPUS_RATE,
            });
        }

        // Fallback: device native rate, resample to/from Opus in capture/playback.
        let default = if is_input {
            device.default_input_config()
        } else {
            device.default_output_config()
        }
        .map_err(|e| anyhow!("no default audio config: {e}"))?;
        if default.sample_format() != SampleFormat::F32 {
            return Err(anyhow!(
                "the {} device offers {:?} samples but 32-bit float is required; \
                 pick another device in the audio settings",
                if is_input { "input" } else { "output" },
                default.sample_format()
            ));
        }

        let sample_rate = default.sample_rate();
        let stream: StreamConfig = default.config();
        info!(
            "audio {direction}: {} Hz {}ch (will resample for Opus)",
            sample_rate, stream.channels
        );
        Ok(Self {
            stream,
            sample_rate,
        })
    }
}

/// Picks the f32 range that covers 48 kHz with the fewest channels (mono preferred).
fn best_opus_range(ranges: &[SupportedStreamConfigRange]) -> Option<&SupportedStreamConfigRange> {
    ranges
        .iter()
        .filter(|r| {
            r.sample_format() == SampleFormat::F32
                && r.min_sample_rate() <= OPUS_RATE
                && r.max_sample_rate() >= OPUS_RATE
        })
        .min_by_key(|r| (r.channels() != 1, r.channels()))
}

pub fn frame_samples(sample_rate: u32) -> usize {
    (sample_rate as usize * FRAME_MS as usize) / 1000
}

/// Linear resample mono F32 buffer to target sample count.
pub fn resample_linear(input: &[f32], out_len: usize) -> Vec<f32> {
    if input.is_empty() {
        return vec![0.0; out_len];
    }
    if input.len() == out_len {
        return input.to_vec();
    }
    let mut out = Vec::with_capacity(out_len);
    for i in 0..out_len {
        let src = i as f64 * (input.len() - 1) as f64 / (out_len - 1).max(1) as f64;
        let lo = src.floor() as usize;
        let hi = (lo + 1).min(input.len() - 1);
        let t = src - lo as f64;
        out.push(input[lo] * (1.0 - t) as f32 + input[hi] * t as f32);
    }
    out
}

/// Resample between two sample rates (mono).
pub fn resample_rate(input: &[f32], from_hz: u32, to_hz: u32) -> Vec<f32> {
    if from_hz == to_hz {
        return input.to_vec();
    }
    let out_len = ((input.len() as u64 * to_hz as u64) / from_hz as u64) as usize;
    resample_linear(input, out_len.max(1))
}

#[cfg(test)]
mod tests {
    use super::{
        OPUS_RATE, SampleFormat, SupportedStreamConfigRange, best_opus_range,
        bitrate_bps_from_kbps, frame_ms_from_interval, jitter_ms_from_setting,
    };

    use cpal::SupportedBufferSize;

    fn range(
        channels: u16,
        min: u32,
        max: u32,
        format: SampleFormat,
    ) -> SupportedStreamConfigRange {
        SupportedStreamConfigRange::new(channels, min, max, SupportedBufferSize::Unknown, format)
    }

    #[test]
    fn config_prefers_mono_f32_at_the_opus_rate() {
        let ranges = [
            range(2, 1, 384_000, SampleFormat::F32),
            range(1, 1, 384_000, SampleFormat::I16),
            range(1, 1, 384_000, SampleFormat::F32),
        ];
        let best = best_opus_range(&ranges).expect("f32 range");
        assert_eq!(
            (best.channels(), best.sample_format()),
            (1, SampleFormat::F32)
        );
    }

    #[test]
    fn config_falls_back_to_stereo_and_rejects_non_f32_or_wrong_rate() {
        let stereo = [range(2, 8_000, 96_000, SampleFormat::F32)];
        assert_eq!(best_opus_range(&stereo).map(|r| r.channels()), Some(2));
        let unusable = [
            range(1, 8_000, 44_100, SampleFormat::F32),
            range(1, 1, 96_000, SampleFormat::I16),
        ];
        assert!(best_opus_range(&unusable).is_none());
        assert_eq!(OPUS_RATE, 48_000);
    }

    #[test]
    fn jitter_size_maps_to_ms() {
        assert_eq!(jitter_ms_from_setting(0), 20);
        assert_eq!(jitter_ms_from_setting(1), 40);
        assert_eq!(jitter_ms_from_setting(2), 80);
    }

    #[test]
    fn packet_interval_maps_to_frame_ms() {
        assert_eq!(frame_ms_from_interval(0), 10);
        assert_eq!(frame_ms_from_interval(1), 20);
        assert_eq!(frame_ms_from_interval(2), 40);
    }

    #[test]
    fn bitrate_kbps_to_bps() {
        assert_eq!(bitrate_bps_from_kbps(64.0), 64_000);
    }
}
