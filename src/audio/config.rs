use anyhow::{Result, anyhow};
use cpal::traits::DeviceTrait;
use cpal::{
    BufferSize, SampleFormat, StreamConfig, SupportedBufferSize, SupportedStreamConfig,
    SupportedStreamConfigRange,
};
use tracing::{info, warn};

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
        Self::find_with_buffer(device, is_input, false)
    }

    /// Selects a voice device config and requests about 20 ms of buffering when supported.
    pub(super) fn find_for_voice(device: &cpal::Device, is_input: bool) -> Result<Self> {
        Self::find_with_buffer(device, is_input, true)
    }

    fn find_with_buffer(device: &cpal::Device, is_input: bool, for_voice: bool) -> Result<Self> {
        let ranges: Vec<_> = if is_input {
            device.supported_input_configs()?.collect()
        } else {
            device.supported_output_configs()?.collect()
        };

        // Streams are built with f32 callbacks, so only f32 configurations are usable.
        // Prefer 48 kHz (Opus native rate) with the fewest channels, mono first.
        let direction = if is_input { "in" } else { "out" };
        if let Some(range) = best_opus_range(&ranges) {
            let stream = stream_config(&range.with_sample_rate(OPUS_RATE), for_voice);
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
        let stream = stream_config(&default, for_voice);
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

fn stream_config(supported: &SupportedStreamConfig, for_voice: bool) -> StreamConfig {
    stream_config_for_platform(
        supported,
        for_voice,
        cfg!(any(target_os = "macos", target_os = "ios")),
    )
}

fn stream_config_for_platform(
    supported: &SupportedStreamConfig,
    for_voice: bool,
    apple_platform: bool,
) -> StreamConfig {
    let mut stream = supported.config();
    // Backend defaults can buffer seconds of audio. This device request is independent
    // of the Opus frame size and the receiver's jitter buffer.
    if for_voice
        && !apple_platform
        && let SupportedBufferSize::Range { min, max } = *supported.buffer_size()
        && max >= min.max(1)
    {
        let frames = stream.sample_rate / 50; // 20 ms, in frames per channel.
        stream.buffer_size = BufferSize::Fixed(frames.clamp(min.max(1), max));
    }
    stream
}

/// Opens and starts one stream, retrying a synchronous unsupported-config error with a default
/// buffer. Errors reported asynchronously by the backend cannot be retried here.
pub(super) fn start_voice_stream<T>(
    mut config: StreamConfig,
    direction: &str,
    mut start: impl FnMut(StreamConfig) -> Result<T>,
) -> Result<T> {
    let stream = match start(config) {
        Err(error)
            if config.buffer_size != BufferSize::Default && is_unsupported_config(&error) =>
        {
            warn!(
                direction,
                requested_buffer = ?config.buffer_size,
                error = %format_args!("{error:#}"),
                "voice audio stream failed to start; retrying with the default buffer"
            );
            config.buffer_size = BufferSize::Default;
            start(config)?
        }
        result => result?,
    };
    info!(
        direction,
        sample_rate = config.sample_rate,
        requested_buffer = ?config.buffer_size,
        "voice audio stream started"
    );
    Ok(stream)
}

fn is_unsupported_config(error: &anyhow::Error) -> bool {
    error
        .downcast_ref::<cpal::Error>()
        .is_some_and(|error| error.kind() == cpal::ErrorKind::UnsupportedConfig)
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
    use cpal::{BufferSize, StreamConfig, SupportedBufferSize, SupportedStreamConfig};

    use super::{
        OPUS_RATE, SampleFormat, SupportedStreamConfigRange, best_opus_range,
        bitrate_bps_from_kbps, frame_ms_from_interval, jitter_ms_from_setting, start_voice_stream,
        stream_config, stream_config_for_platform,
    };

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
    fn voice_stream_requests_twenty_ms_at_device_rate_within_its_range() {
        for (sample_rate, min, max, frames) in [
            (48_000, 128, 4096, 960),
            (44_100, 0, 4096, 882),
            (48_000, 1024, 4096, 1024),
            (48_000, 128, 512, 512),
        ] {
            let supported = SupportedStreamConfig::new(
                2,
                sample_rate,
                SupportedBufferSize::Range { min, max },
                SampleFormat::F32,
            );
            assert_eq!(
                stream_config_for_platform(&supported, true, false),
                StreamConfig {
                    channels: 2,
                    sample_rate,
                    buffer_size: BufferSize::Fixed(frames),
                }
            );
            assert_eq!(stream_config(&supported, false), supported.config());
        }
    }

    #[test]
    fn voice_stream_keeps_default_when_no_valid_buffer_range_is_reported() {
        for size in [
            SupportedBufferSize::Unknown,
            SupportedBufferSize::Range { min: 0, max: 0 },
            SupportedBufferSize::Range {
                min: 1024,
                max: 512,
            },
        ] {
            let supported = SupportedStreamConfig::new(1, 48_000, size, SampleFormat::F32);
            assert_eq!(stream_config(&supported, true), supported.config());
        }
    }

    #[test]
    fn voice_stream_uses_default_buffer_on_apple_and_fixed_buffer_elsewhere() {
        let supported = SupportedStreamConfig::new(
            2,
            48_000,
            SupportedBufferSize::Range {
                min: 128,
                max: 4096,
            },
            SampleFormat::F32,
        );

        assert_eq!(
            stream_config_for_platform(&supported, true, true),
            supported.config()
        );
        assert_eq!(
            stream_config_for_platform(&supported, true, false).buffer_size,
            BufferSize::Fixed(960)
        );
    }

    const FIXED_STREAM: StreamConfig = StreamConfig {
        channels: 2,
        sample_rate: 44_100,
        buffer_size: BufferSize::Fixed(882),
    };
    const DEFAULT_STREAM: StreamConfig = StreamConfig {
        buffer_size: BufferSize::Default,
        ..FIXED_STREAM
    };

    #[test]
    fn voice_stream_keeps_fixed_buffer_when_start_succeeds() {
        let mut attempts = Vec::new();
        start_voice_stream(FIXED_STREAM, "capture", |config| {
            attempts.push(config);
            Ok(())
        })
        .expect("fixed stream started");

        assert_eq!(attempts, [FIXED_STREAM]);
    }

    #[test]
    fn voice_stream_retries_start_changing_only_the_buffer_size() {
        let mut attempts = Vec::new();
        start_voice_stream(FIXED_STREAM, "playback", |config| {
            attempts.push(config);
            if config.buffer_size != BufferSize::Default {
                return Err(anyhow::Error::new(cpal::Error::new(
                    cpal::ErrorKind::UnsupportedConfig,
                ))
                .context("backend rejected the fixed buffer"));
            }
            Ok(())
        })
        .expect("default stream started");

        assert_eq!(attempts, [FIXED_STREAM, DEFAULT_STREAM]);
    }

    #[test]
    fn voice_stream_does_not_retry_an_unrelated_start_error() {
        let mut attempts = Vec::new();
        let result = start_voice_stream(FIXED_STREAM, "playback", |config| {
            attempts.push(config);
            Err::<(), _>(anyhow::Error::new(cpal::Error::new(
                cpal::ErrorKind::DeviceBusy,
            )))
        });

        assert_eq!(attempts, [FIXED_STREAM]);
        assert_eq!(
            result
                .unwrap_err()
                .downcast_ref::<cpal::Error>()
                .unwrap()
                .kind(),
            cpal::ErrorKind::DeviceBusy
        );
    }

    #[test]
    fn voice_stream_returns_default_error_without_retrying_default() {
        for (initial, expected) in [
            (FIXED_STREAM, &[FIXED_STREAM, DEFAULT_STREAM][..]),
            (DEFAULT_STREAM, &[DEFAULT_STREAM][..]),
        ] {
            let mut attempts = Vec::new();
            let result = start_voice_stream(initial, "capture", |config| {
                attempts.push(config);
                if config.buffer_size != BufferSize::Default {
                    return Err(anyhow::Error::new(cpal::Error::new(
                        cpal::ErrorKind::UnsupportedConfig,
                    )));
                }
                Err::<(), _>(anyhow::anyhow!("default stream failed"))
            });

            assert_eq!(attempts, expected);
            assert_eq!(result.unwrap_err().to_string(), "default stream failed");
        }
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
