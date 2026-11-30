use crate::jitter::{BufferedPacket, JitterBuffer};
use anyhow::{Context, Result};
use cpal::traits::{DeviceTrait, StreamTrait};
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, AtomicU64, Ordering},
    mpsc::TryRecvError,
};
use std::time::{Duration, Instant};
use tracing::warn;

use crate::audio::IncomingVoice;
use crate::audio::config::{self, AudioConfig, OPUS_RATE};
use crate::audio::diagnostics::{AudioStage, Diagnostics};

#[derive(Debug, Clone)]
pub struct JitterConfig {
    pub target_ms: u32,
    pub adaptive: bool,
}

#[allow(clippy::too_many_arguments)]
pub fn run(
    device: cpal::Device,
    cfg: AudioConfig,
    opus_rx: std::sync::mpsc::Receiver<IncomingVoice>,
    output_volume: Arc<Mutex<f32>>,
    jitter_cfg: Arc<Mutex<JitterConfig>>,
    last_remote_voice_ms: Arc<AtomicU64>,
    media_mixer: super::media::MediaMixer,
    effects: super::effects::EffectQueue,
    diagnostics: Arc<Diagnostics>,
) -> Result<()> {
    let mut decoder = opus::Decoder::new(OPUS_RATE, opus::Channels::Mono)?;
    let pb: Arc<Mutex<Vec<f32>>> = Arc::new(Mutex::new(Vec::new()));
    let out_channels = cfg.stream.channels as usize;
    let needs_resample = cfg.sample_rate != OPUS_RATE;
    let opus_frame = config::frame_samples(OPUS_RATE);

    let _stream = config::start_voice_stream(cfg.stream, "playback", |stream_config| {
        let started = Arc::new(AtomicBool::new(false));
        let callback_started = Arc::clone(&started);
        let pb2 = pb.clone();
        let vol2 = output_volume.clone();
        let media_queues = media_mixer.queues.clone();
        let error_diagnostics = diagnostics.clone();
        let effects_playback = effects.clone();
        let stream = device
            .build_output_stream(
                stream_config,
                move |out: &mut [f32], _| {
                    render_if_started(out, &callback_started, |out| {
                        let gain = (*vol2.lock().unwrap() / 100.0).clamp(0.0, 2.0);
                        let mut buf = pb2.lock().unwrap();
                        if out_channels == 1 {
                            let n = buf.len().min(out.len());
                            for (o, s) in out[..n].iter_mut().zip(buf[..n].iter()) {
                                *o = s * gain;
                            }
                            buf.drain(..n);
                            out[n..].fill(0.0);
                        } else {
                            let frames = out.len() / out_channels;
                            for i in 0..frames {
                                let sample = if i < buf.len() { buf[i] * gain } else { 0.0 };
                                for ch in 0..out_channels {
                                    out[i * out_channels + ch] = sample;
                                }
                            }
                            let drain_n = frames.min(buf.len());
                            buf.drain(..drain_n);
                        }
                        effects_playback.mix_into(out, out_channels);
                        if let Ok(mut queues) = media_queues.lock() {
                            for frame in out.chunks_mut(out_channels) {
                                let mut mixed = [0.0f32; 2];
                                for samples in
                                    queues.values_mut().filter_map(|queue| queue.pop_front())
                                {
                                    mixed[0] += samples[0];
                                    mixed[1] += samples[1];
                                }
                                for (channel, sample) in frame.iter_mut().enumerate() {
                                    let value = if out_channels == 1 || channel > 1 {
                                        (mixed[0] + mixed[1]) * 0.5
                                    } else {
                                        mixed[channel]
                                    };
                                    *sample = (*sample + value * gain).clamp(-1.0, 1.0);
                                }
                            }
                        }
                    });
                },
                move |e| {
                    error_diagnostics.report(
                        AudioStage::Playback,
                        false,
                        format!("output stream: {e}"),
                    )
                },
                None,
            )
            .context("cannot open the audio output stream")?;
        stream
            .play()
            .context("cannot start the audio output stream")?;
        started.store(true, Ordering::Release);
        Ok(stream)
    })?;

    let clock = Instant::now();
    let initial = jitter_cfg.lock().unwrap();
    let mut jitter = JitterBuffer::new(initial.target_ms, initial.adaptive);
    drop(initial);
    let mut stream_open = true;

    while stream_open || !jitter.is_empty() {
        let cfg_now = jitter_cfg.lock().unwrap().clone();
        jitter.set_target_ms(cfg_now.target_ms);
        if jitter.is_adaptive() != cfg_now.adaptive {
            let target = jitter.target_ms();
            let now_ms = clock.elapsed().as_millis() as u64;
            let mut new_jb = JitterBuffer::new(target, cfg_now.adaptive);
            while let Some(mut pkt) = jitter.pop_ready(now_ms) {
                pkt.arrived_at = now_ms;
                new_jb.push(pkt);
            }
            jitter = new_jb;
            tracing::info!(adaptive = cfg_now.adaptive, "jitter: adaptive mode toggled");
        }
        loop {
            match opus_rx.try_recv() {
                Ok(pkt) => {
                    last_remote_voice_ms.store(
                        std::time::SystemTime::now()
                            .duration_since(std::time::UNIX_EPOCH)
                            .map(|d| d.as_millis() as u64)
                            .unwrap_or(0),
                        Ordering::Relaxed,
                    );
                    jitter.push(BufferedPacket {
                        voice_seq: pkt.voice_seq,
                        timestamp: pkt.timestamp,
                        channel_id: pkt.channel_id,
                        opus_data: pkt.opus_data,
                        arrived_at: clock.elapsed().as_millis() as u64,
                    });
                    diagnostics.count_received();
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    stream_open = false;
                    break;
                }
            }
        }
        let now_ms = clock.elapsed().as_millis() as u64;
        while let Some(pkt) = jitter.pop_ready(now_ms) {
            decode_into_playback(
                &mut decoder,
                &pkt.opus_data,
                opus_frame,
                needs_resample,
                cfg.sample_rate,
                &pb,
                &diagnostics,
            );
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    Ok(())
}

fn decode_into_playback(
    decoder: &mut opus::Decoder,
    data: &[u8],
    opus_frame: usize,
    needs_resample: bool,
    device_rate: u32,
    pb: &Arc<Mutex<Vec<f32>>>,
    diagnostics: &Diagnostics,
) {
    let mut pcm = vec![0f32; opus_frame];
    match decoder.decode_float(data, &mut pcm, false) {
        Ok(n) => {
            pcm.truncate(n);
            let samples = if needs_resample {
                config::resample_rate(&pcm, OPUS_RATE, device_rate)
            } else {
                pcm
            };
            pb.lock().unwrap().extend_from_slice(&samples);
            diagnostics.count_decoded();
        }
        Err(e) => warn!("decode: {e}"),
    }
}

fn render_if_started(output: &mut [f32], started: &AtomicBool, render: impl FnOnce(&mut [f32])) {
    if started.load(Ordering::Acquire) {
        render(output);
    } else {
        output.fill(0.0);
    }
}

#[cfg(test)]
mod tests {
    use std::collections::VecDeque;
    use std::sync::{Arc, Mutex, atomic::AtomicBool};

    use super::render_if_started;
    use crate::audio::pipeline::{effects::EffectQueue, media::MediaMixer};

    #[test]
    fn failed_playback_attempt_does_not_consume_shared_audio_queues() {
        let started = AtomicBool::new(false);
        let voice = Arc::new(Mutex::new(vec![0.5]));
        let effects = EffectQueue::new(48_000);
        effects.push(&[0.25]);
        let media = MediaMixer::new(48_000);
        media
            .queues
            .lock()
            .unwrap()
            .insert("track".to_owned(), VecDeque::from([[0.125, 0.125]]));
        let mut output = [1.0; 2];

        render_if_started(&mut output, &started, |out| {
            voice.lock().unwrap().clear();
            effects.mix_into(out, 2);
            media
                .queues
                .lock()
                .unwrap()
                .get_mut("track")
                .unwrap()
                .pop_front();
        });

        assert_eq!(output, [0.0; 2]);
        assert_eq!(*voice.lock().unwrap(), [0.5]);
        let mut later_output = [0.0; 2];
        effects.mix_into(&mut later_output, 2);
        assert_eq!(later_output, [0.25; 2]);
        assert_eq!(media.queues.lock().unwrap()["track"].len(), 1);
    }
}
