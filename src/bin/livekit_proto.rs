//! LiveKit voice prototype: connect to a self-hosted LiveKit server over WSS
//! (IP or domain, IPv6 supported), publish the microphone and play remote audio.
//! The legacy UDP voice path is untouched; this binary is opt-in via the
//! `livekit-proto` feature.
//!
//! Usage:
//!   vnox-livekit-proto --url wss://[2001:db8::1]:7880 --token <JWT> [--room vnox]

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

use anyhow::{Context, Result, anyhow};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{Sample, SampleFormat, SizedSample};
use futures_util::StreamExt;
use livekit::options::TrackPublishOptions;
use livekit::track::{LocalAudioTrack, LocalTrack, RemoteTrack, TrackSource};
use livekit::webrtc::audio_frame::AudioFrame;
use livekit::webrtc::audio_source::native::NativeAudioSource;
use livekit::webrtc::audio_stream::native::NativeAudioStream;
use livekit::webrtc::prelude::{AudioSourceOptions, RtcAudioSource};
use livekit::{Room, RoomEvent, RoomOptions};
use tracing::{info, warn};
use tracing_subscriber::EnvFilter;

const DEFAULT_SAMPLE_RATE: u32 = 48_000;
const SOURCE_QUEUE_MS: u32 = 1000;
const PEAK_LOG_THRESHOLD: u16 = 1000;

#[derive(Debug, clap::Parser)]
struct Args {
    /// LiveKit WebSocket endpoint, e.g. wss://[2001:db8::1]:7880
    #[arg(long)]
    url: String,
    /// LiveKit access token (JWT) for one room.
    #[arg(long)]
    token: String,
    /// Room to join.
    #[arg(long, default_value = "vnox-proto")]
    room: String,
}

/// Shared playback buffer between remote-audio readers and the output callback.
struct Playback {
    sink: Arc<Mutex<VecDeque<i16>>>,
    sample_rate: u32,
    _stream: cpal::Stream,
}

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .init();
    let args = <Args as clap::Parser>::parse();

    let mut options = RoomOptions::default();
    options.auto_subscribe = true;
    info!(url = %args.url, room = %args.room, "connecting to LiveKit");
    let (room, _) = Room::connect(&args.url, &args.token, options)
        .await
        .context("LiveKit connect failed (TLS/IPv6/route)")?;
    let room = Arc::new(room);
    info!(room = %room.name(), "connected");

    // Publish the default microphone as a mono audio track.
    let host = cpal::default_host();
    let input = host
        .default_input_device()
        .context("no default microphone available")?;
    let input_config = input
        .default_input_config()
        .context("no microphone config")?;
    let sample_rate = input_config.sample_rate().0;
    let channels = usize::from(input_config.channels());

    let source = NativeAudioSource::new(
        AudioSourceOptions::default(),
        sample_rate,
        1,
        SOURCE_QUEUE_MS,
    );
    let mic =
        LocalAudioTrack::create_audio_track("microphone", RtcAudioSource::Native(source.clone()));
    room.local_participant()
        .publish_track(
            LocalTrack::Audio(mic),
            TrackPublishOptions {
                source: TrackSource::Microphone,
                ..Default::default()
            },
        )
        .await
        .context("failed to publish microphone")?;
    info!(sample_rate, "microphone published");

    let playback = build_playback(&host)?;
    match &playback {
        Some(_) => info!("remote audio plays on the default output device"),
        None => warn!("no output device; remote audio is peak-logged only"),
    }

    // Capture the microphone and push 10 ms frames into the LiveKit source.
    let (tx, rx) = tokio::sync::mpsc::unbounded_channel::<Vec<i16>>();
    let capture_stream = match input_config.sample_format() {
        SampleFormat::F32 => {
            build_capture_stream::<f32>(&input, input_config.clone().into(), channels, tx)
        }
        SampleFormat::I16 => {
            build_capture_stream::<i16>(&input, input_config.clone().into(), channels, tx)
        }
        SampleFormat::U16 => {
            build_capture_stream::<u16>(&input, input_config.clone().into(), channels, tx)
        }
        other => return Err(anyhow!("unsupported microphone sample format: {other:?}")),
    }?;
    capture_stream.play()?;
    info!(device = %input.name().unwrap_or_else(|_| "unknown".to_string()), "capturing microphone");
    let capture = tokio::spawn(capture_task(source, sample_rate, rx));

    let events = tokio::spawn(event_task(room.clone(), playback));

    tokio::select! {
        _ = tokio::signal::ctrl_c() => info!("ctrl-c received, shutting down"),
        res = events => match res {
            Ok(()) => info!("room event loop ended"),
            Err(e) => warn!(error = %e, "event task failed"),
        },
        res = capture => match res {
            Ok(Ok(())) => info!("capture ended"),
            Ok(Err(e)) => warn!(error = %e, "capture failed"),
            Err(e) => warn!(error = %e, "capture task join failed"),
        },
    }

    room.close().await.context("failed to close room")?;
    Ok(())
}

/// Build a cpal input stream that downmixes to mono i16 and forwards chunks.
fn build_capture_stream<T>(
    device: &cpal::Device,
    config: cpal::StreamConfig,
    channels: usize,
    tx: tokio::sync::mpsc::UnboundedSender<Vec<i16>>,
) -> Result<cpal::Stream>
where
    T: SizedSample + Send + 'static,
{
    let stream = device
        .build_input_stream(
            config,
            move |data: &[T], _| {
                let mono: Vec<i16> = data
                    .iter()
                    .step_by(channels)
                    .map(|s| {
                        let f: f32 = s.to_sample();
                        (f.clamp(-1.0, 1.0) * i16::MAX as f32) as i16
                    })
                    .collect();
                if tx.send(mono).is_err() {
                    warn!("capture receiver dropped; stopping capture pushes");
                }
            },
            |err| warn!(%err, "capture stream error"),
            None,
        )
        .context("failed to build microphone stream")?;
    Ok(stream)
}

/// Chunk captured samples into 10 ms frames and feed the LiveKit source.
async fn capture_task(
    source: NativeAudioSource,
    sample_rate: u32,
    mut rx: tokio::sync::mpsc::UnboundedReceiver<Vec<i16>>,
) -> Result<()> {
    let frame_len = (sample_rate / 100) as usize; // 10 ms of mono audio
    let mut pending: Vec<i16> = Vec::new();
    while let Some(chunk) = rx.recv().await {
        pending.extend_from_slice(&chunk);
        while pending.len() >= frame_len {
            let data: Vec<i16> = pending.drain(..frame_len).collect();
            let frame = AudioFrame {
                data: data.into(),
                sample_rate,
                num_channels: 1,
                samples_per_channel: frame_len as u32,
            };
            if let Err(e) = source.capture_frame(&frame).await {
                warn!(error = %e, "failed to push audio frame");
            }
        }
    }
    Ok(())
}

/// Open the default output device and drain the shared playback buffer in its callback.
fn build_playback(host: &cpal::Host) -> Result<Option<Playback>> {
    let Some(device) = host.default_output_device() else {
        return Ok(None);
    };
    let config = device.default_output_config().context("no output config")?;
    let sample_rate = config.sample_rate().0;
    let sink = Arc::new(Mutex::new(VecDeque::new()));
    let callback_sink = sink.clone();
    let stream = device
        .build_output_stream(
            config.into(),
            move |data: &mut [f32], _| match callback_sink.lock() {
                Ok(mut queue) => {
                    for sample in data.iter_mut() {
                        *sample = match queue.pop_front() {
                            Some(s) => f32::from(s) / f32::from(i16::MAX),
                            None => 0.0,
                        };
                    }
                }
                Err(_) => data.fill(0.0),
            },
            |err| warn!(%err, "playback stream error"),
            None,
        )
        .context("failed to build output stream")?;
    stream.play()?;
    Ok(Some(Playback {
        sink,
        sample_rate,
        _stream: stream,
    }))
}

/// Log room events and pipe subscribed remote audio into the playback buffer.
async fn event_task(room: Arc<Room>, playback: Option<Playback>) {
    let sink = playback.as_ref().map(|p| p.sink.clone());
    let rate = playback
        .as_ref()
        .map_or(DEFAULT_SAMPLE_RATE, |p| p.sample_rate);
    let mut events = room.subscribe();
    while let Some(event) = events.recv().await {
        match event {
            RoomEvent::ParticipantConnected(p) => {
                info!(participant = %p.identity(), "participant connected")
            }
            RoomEvent::TrackSubscribed {
                track, participant, ..
            } => {
                info!(participant = %participant.identity(), track = %track.name(), kind = ?track.kind(), "track subscribed");
                if let RemoteTrack::Audio(audio) = track {
                    spawn_remote_audio(audio.rtc_track(), rate, sink.clone());
                }
            }
            RoomEvent::ParticipantDisconnected(p) => {
                info!(participant = %p.identity(), "participant left")
            }
            RoomEvent::Disconnected { reason } => {
                warn!(?reason, "room disconnected");
                break;
            }
            _ => {}
        }
    }
}

/// Read frames from one remote audio track into the playback buffer (or peak-log).
fn spawn_remote_audio(
    rtc_track: livekit::webrtc::audio_track::RtcAudioTrack,
    sample_rate: u32,
    sink: Option<Arc<Mutex<VecDeque<i16>>>>,
) {
    let mut stream = NativeAudioStream::new(rtc_track, sample_rate as i32, 1, None);
    tokio::spawn(async move {
        while let Some(frame) = stream.next().await {
            let peak = frame
                .data
                .iter()
                .map(|s| s.unsigned_abs())
                .max()
                .unwrap_or(0);
            if let Some(sink) = &sink {
                if let Ok(mut queue) = sink.lock() {
                    queue.extend(frame.data.iter().copied());
                    // Cap the buffer at ~1 s of audio to bound memory.
                    while queue.len() > sample_rate as usize {
                        queue.pop_front();
                    }
                }
            }
            if peak > PEAK_LOG_THRESHOLD {
                info!(peak, "remote audio frame");
            }
        }
    });
}
