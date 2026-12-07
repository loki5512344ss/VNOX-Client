use cpal::{BufferSize, StreamConfig, SupportedBufferSize, SupportedStreamConfig};

use super::{
    OPUS_RATE, SampleFormat, SupportedStreamConfigRange, best_opus_range, bitrate_bps_from_kbps,
    frame_ms_from_interval, jitter_ms_from_setting, start_voice_stream, stream_config,
    stream_config_for_platform,
};

fn range(channels: u16, min: u32, max: u32, format: SampleFormat) -> SupportedStreamConfigRange {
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
            return Err(
                anyhow::Error::new(cpal::Error::new(cpal::ErrorKind::UnsupportedConfig))
                    .context("backend rejected the fixed buffer"),
            );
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
