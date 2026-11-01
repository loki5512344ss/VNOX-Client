//! Explicit, bounded local microphone monitoring. No network or voice-session access.
use super::{
    DenoiseState,
    config::{AudioConfig, OPUS_RATE},
    devices,
};
use anyhow::{Context, Result};
use cpal::traits::{DeviceTrait, StreamTrait};
use std::{
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering},
    },
    time::{Duration, Instant},
};

const FRAME: usize = 480;
const PREFILL: usize = OPUS_RATE as usize / 50; // 20 ms absorbs callback scheduling variation.
const HIGH_WATER: usize = OPUS_RATE as usize / 25; // Trim at 40 ms, never accumulate old speech.
const CAPACITY: usize = OPUS_RATE as usize * 60 / 1000;

/// One producer, one consumer. Only the consumer advances `read`; a full writer drops new
/// samples. Slots are atomic as well, so no unsafe shared memory or realtime mutex is needed.
struct MonitorQueue {
    samples: Box<[AtomicU32]>,
    read: AtomicUsize,
    write: AtomicUsize,
    overrun: AtomicBool,
}
impl MonitorQueue {
    fn new(capacity: usize) -> Self {
        Self {
            samples: (0..capacity).map(|_| AtomicU32::new(0)).collect(),
            read: AtomicUsize::new(0),
            write: AtomicUsize::new(0),
            overrun: AtomicBool::new(false),
        }
    }
    fn push(&self, sample: f32) -> bool {
        let write = self.write.load(Ordering::Relaxed);
        if write.wrapping_sub(self.read.load(Ordering::Acquire)) >= self.samples.len() {
            self.overrun.store(true, Ordering::Release);
            return false;
        }
        self.samples[write % self.samples.len()].store(sample.to_bits(), Ordering::Relaxed);
        self.write.store(write.wrapping_add(1), Ordering::Release);
        true
    }
    fn pop(&self) -> Option<f32> {
        let read = self.read.load(Ordering::Relaxed);
        if read == self.write.load(Ordering::Acquire) {
            return None;
        }
        let sample =
            f32::from_bits(self.samples[read % self.samples.len()].load(Ordering::Relaxed));
        self.read.store(read.wrapping_add(1), Ordering::Release);
        Some(sample)
    }
    fn len(&self) -> usize {
        self.write
            .load(Ordering::Acquire)
            .wrapping_sub(self.read.load(Ordering::Acquire))
    }
    fn trim_to(&self, target: usize) {
        let read = self.read.load(Ordering::Relaxed);
        let count = self.write.load(Ordering::Acquire).wrapping_sub(read);
        if count > target {
            self.read
                .store(read.wrapping_add(count - target), Ordering::Release);
        }
    }
}

/// Rational phase survives callback boundaries, including non-integral 44.1/48 kHz ratios.
struct InputResampler {
    from: u64,
    to: u64,
    index: u64,
    next: u64,
    previous: Option<f32>,
}
impl InputResampler {
    fn new(from: u32, to: u32) -> Self {
        Self {
            from: from.into(),
            to: to.into(),
            index: 0,
            next: 0,
            previous: None,
        }
    }
    fn sample(&mut self, value: f32, mut emit: impl FnMut(f32)) {
        if let Some(previous) = self.previous {
            let end = self.index * self.to;
            let start = (self.index - 1) * self.to;
            while self.next <= end {
                let fraction = (self.next - start) as f64 / self.to as f64;
                emit(previous + (value - previous) * fraction as f32);
                self.next += self.from;
            }
        } else {
            emit(value);
            self.next = self.from;
        }
        self.previous = Some(value);
        self.index += 1;
    }
}

struct Playback {
    current: f32,
    next: f32,
    phase: f64,
    started: bool,
    gain: f32,
    last: f32,
    filtered_depth: f64,
    underruns: usize,
    trims: usize,
}
impl Default for Playback {
    fn default() -> Self {
        Self {
            current: 0.0,
            next: 0.0,
            phase: 0.0,
            started: false,
            gain: 0.0,
            last: 0.0,
            filtered_depth: PREFILL as f64,
            underruns: 0,
            trims: 0,
        }
    }
}
impl Playback {
    fn render(
        &mut self,
        queue: &MonitorQueue,
        data: &mut [f32],
        channels: usize,
        rate: u32,
        volume: f32,
    ) {
        let depth = queue.len();
        let overrun = queue.overrun.swap(false, Ordering::AcqRel);
        if overrun || depth > HIGH_WATER {
            // A full writer drops new data. After a stalled output this queue may contain
            // old speech of arbitrary age, so flush it and prefill fresh capture instead.
            queue.trim_to(if overrun { 0 } else { PREFILL });
            self.trims += 1;
            self.started = false;
            self.gain = 0.0;
        }
        // Independent device clocks drift. A slow, bounded servo changes the resampling
        // ratio by at most 0.2%, rather than periodically dropping whole 10 ms frames.
        self.filtered_depth += (queue.len() as f64 - self.filtered_depth) * 0.02;
        let correction =
            ((self.filtered_depth - PREFILL as f64) / OPUS_RATE as f64 * 0.5).clamp(-0.002, 0.002);
        let step = OPUS_RATE as f64 / rate as f64 * (1.0 + correction);
        for frame in data.chunks_mut(channels) {
            if !self.started && queue.len() >= PREFILL {
                self.current = queue.pop().unwrap_or(0.0);
                self.next = queue.pop().unwrap_or(0.0);
                self.phase = 0.0;
                self.started = true;
                self.gain = 0.0;
            }
            let value = if self.started {
                self.gain = (self.gain + 1.0 / 64.0).min(1.0);
                let value =
                    (self.current + (self.next - self.current) * self.phase as f32) * self.gain;
                self.phase += step;
                while self.phase >= 1.0 {
                    self.phase -= 1.0;
                    self.current = self.next;
                    if let Some(next) = queue.pop() {
                        self.next = next;
                    } else {
                        self.started = false;
                        self.underruns += 1;
                        break;
                    }
                }
                self.last = value;
                value
            } else {
                // A short release avoids discontinuities on an underrun; prefill before restart.
                self.last *= 0.95;
                if self.last.abs() < 0.00001 {
                    self.last = 0.0;
                }
                self.last
            };
            frame.fill(value.clamp(-1.0, 1.0) * 0.5 * volume);
        }
    }
}

struct Meter {
    level: f32,
    observed: Instant,
    hold_until: Instant,
}
impl Default for Meter {
    fn default() -> Self {
        let now = Instant::now();
        Self {
            level: 0.0,
            observed: now,
            hold_until: now,
        }
    }
}
impl Meter {
    fn read(&mut self, peak: f32, now: Instant) -> f32 {
        let decay_start = self.observed.max(self.hold_until);
        if now > decay_start {
            self.level *= (-(now - decay_start).as_secs_f32() / 0.18).exp();
        }
        if peak >= self.level && peak > 0.0 {
            self.level = peak;
            self.hold_until = now + Duration::from_millis(60);
        }
        self.observed = now;
        self.level.clamp(0.0, 1.0)
    }
}

#[derive(Default)]
struct Shared {
    stopped: AtomicBool,
    running: AtomicBool,
    peak: AtomicU32,
    denoise: AtomicBool,
    volume: AtomicU32,
    error: Mutex<Option<String>>,
    meter: Mutex<Meter>,
}

/// A thirty-second local test, stopped immediately when its owner is dropped.
pub struct MicrophoneTest(Arc<Shared>);
impl MicrophoneTest {
    pub fn start(
        input: String,
        output: String,
        denoise: bool,
        volume: f32,
        previous_workers: Option<Arc<AtomicUsize>>,
    ) -> Result<Self> {
        let shared = Arc::new(Shared::default());
        shared.running.store(true, Ordering::Release);
        shared.denoise.store(denoise, Ordering::Relaxed);
        shared.volume.store(
            (volume / 100.0).clamp(0.0, 1.0).to_bits(),
            Ordering::Relaxed,
        );
        let worker = shared.clone();
        std::thread::Builder::new()
            .name("microphone-test".into())
            .spawn(move || {
                if let Err(error) = wait_and_monitor(&input, &output, &worker, previous_workers)
                    && let Ok(mut slot) = worker.error.lock()
                {
                    *slot = Some(format!("{error:#}"));
                }
                worker.running.store(false, Ordering::Release);
            })?;
        Ok(Self(shared))
    }
    pub fn stop(&self) {
        self.0.stopped.store(true, Ordering::Release);
    }
    pub fn set_volume(&self, value: f32) {
        self.0
            .volume
            .store((value / 100.0).clamp(0.0, 1.0).to_bits(), Ordering::Relaxed);
    }
    pub fn running(&self) -> bool {
        self.0.running.load(Ordering::Acquire)
    }
    pub fn level(&self) -> f32 {
        let peak = f32::from_bits(self.0.peak.swap(0, Ordering::Relaxed));
        self.0
            .meter
            .lock()
            .map(|mut meter| meter.read(peak, Instant::now()))
            .unwrap_or(peak)
            .clamp(0.0, 1.0)
    }
    pub fn set_denoise(&self, value: bool) {
        self.0.denoise.store(value, Ordering::Relaxed);
    }
    pub fn take_error(&self) -> Option<String> {
        self.0.error.lock().ok()?.take()
    }
}
impl Drop for MicrophoneTest {
    fn drop(&mut self) {
        self.0.stopped.store(true, Ordering::Release);
    }
}

fn wait_and_monitor(
    input: &str,
    output: &str,
    shared: &Arc<Shared>,
    previous: Option<Arc<AtomicUsize>>,
) -> Result<()> {
    if let Some(previous) = previous {
        let deadline = Instant::now() + Duration::from_secs(5);
        while previous.load(Ordering::Acquire) != 0 {
            if shared.stopped.load(Ordering::Acquire) {
                return Ok(());
            }
            anyhow::ensure!(
                Instant::now() < deadline,
                "previous audio streams are still closing; retry shortly"
            );
            std::thread::sleep(Duration::from_millis(10));
        }
    }
    if shared.stopped.load(Ordering::Acquire) {
        return Ok(());
    }
    monitor(input, output, shared)
}

fn monitor(input: &str, output: &str, shared: &Arc<Shared>) -> Result<()> {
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

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn queue_is_bounded_and_only_consumer_discards_old_audio() {
        let queue = MonitorQueue::new(3);
        assert!(queue.push(1.0));
        assert!(queue.push(2.0));
        assert!(queue.push(3.0));
        assert!(!queue.push(4.0));
        queue.trim_to(2);
        assert_eq!(queue.pop(), Some(2.0));
        assert!(queue.push(5.0));
        assert_eq!(queue.pop(), Some(3.0));
        assert_eq!(queue.pop(), Some(5.0));
        assert_eq!(queue.pop(), None);
    }
    #[test]
    fn resampling_is_identical_across_irregular_callback_boundaries() {
        for (from, to) in [(44100, 48000), (96000, 48000), (48000, 48000)] {
            let samples: Vec<_> = (0..from).map(|i| (i as f32 * 0.01).sin()).collect();
            let mut whole = InputResampler::new(from, to);
            let mut expected = Vec::new();
            for &sample in &samples {
                whole.sample(sample, |sample| expected.push(sample));
            }
            let mut split = InputResampler::new(from, to);
            let mut actual = Vec::new();
            for chunk in samples.chunks(137) {
                for &sample in chunk {
                    split.sample(sample, |sample| actual.push(sample));
                }
            }
            assert_eq!(actual, expected);
            assert!((actual.len() as isize - to as isize).abs() <= 2);
        }
    }
    #[test]
    fn stalled_playback_trims_latency_and_underrun_rebuffers() {
        let queue = MonitorQueue::new(CAPACITY);
        for _ in 0..CAPACITY {
            assert!(queue.push(0.5));
        }
        let mut playback = Playback::default();
        let mut output = [0.0; 240];
        playback.render(&queue, &mut output, 1, OPUS_RATE, 1.0);
        assert!(queue.len() < PREFILL);
        assert!(
            output
                .iter()
                .all(|sample| sample.is_finite() && *sample <= 0.25)
        );
        for _ in 0..30 {
            playback.render(&queue, &mut output, 1, OPUS_RATE, 1.0);
        }
        assert!(!playback.started);
        assert!(output.iter().all(|sample| sample.abs() < 0.00001));
    }
    #[test]
    fn overflow_discards_stale_speech_and_waits_for_fresh_capture() {
        let queue = MonitorQueue::new(CAPACITY);
        for _ in 0..CAPACITY {
            assert!(queue.push(0.9));
        }
        for _ in 0..OPUS_RATE {
            assert!(!queue.push(-0.2));
        }
        let mut playback = Playback::default();
        let mut output = [0.0; 240];
        playback.render(&queue, &mut output, 1, OPUS_RATE, 1.0);
        assert_eq!(queue.len(), 0);
        assert!(output.iter().all(|sample| *sample == 0.0));
        for _ in 0..PREFILL {
            assert!(queue.push(-0.2));
        }
        playback.render(&queue, &mut output, 1, OPUS_RATE, 1.0);
        assert!(output.iter().all(|sample| *sample < 0.0));
    }

    #[test]
    fn independent_clocks_and_irregular_callbacks_do_not_accumulate_latency() {
        for (rate, ppm) in [(44100_u32, -1000.0), (48000, 0.0), (96000, 1000.0)] {
            let queue = MonitorQueue::new(CAPACITY);
            let mut playback = Playback::default();
            let mut time = 0.0;
            let mut capture_at = 0.0;
            let mut output = [0.0; 2048];
            for callback in 0..12000 {
                let frames = [137, 256, 91, 480][callback % 4];
                let next = time + frames as f64 / rate as f64;
                while capture_at <= next {
                    for _ in 0..FRAME {
                        assert!(queue.push(0.2));
                    }
                    capture_at += 0.01 / (1.0 + ppm / 1_000_000.0);
                }
                playback.render(&queue, &mut output[..frames], 1, rate, 1.0);
                assert!(output[..frames].iter().all(|sample| sample.is_finite()));
                assert!(queue.len() <= HIGH_WATER);
                time = next;
            }
            assert_eq!(playback.underruns, 0, "rate {rate}, drift {ppm}");
            assert_eq!(playback.trims, 0, "rate {rate}, drift {ppm}");
        }
    }

    #[test]
    fn spsc_transfers_ordered_samples_across_threads_without_locks() {
        let queue = Arc::new(MonitorQueue::new(127));
        let writer = queue.clone();
        let producer = std::thread::spawn(move || {
            for sample in 0..100_000 {
                while !writer.push(sample as f32) {
                    std::thread::yield_now();
                }
            }
        });
        for expected in 0..100_000 {
            let sample = loop {
                if let Some(sample) = queue.pop() {
                    break sample;
                }
                std::thread::yield_now();
            };
            assert_eq!(sample, expected as f32);
        }
        producer.join().unwrap();
        assert_eq!(queue.len(), 0);
    }

    #[test]
    fn meter_holds_peaks_and_releases_smoothly_without_callback_flicker() {
        let now = Instant::now();
        let mut meter = Meter {
            observed: now,
            hold_until: now,
            level: 0.0,
        };
        assert_eq!(meter.read(0.8, now), 0.8);
        assert_eq!(meter.read(0.0, now + Duration::from_millis(16)), 0.8);
        let later = meter.read(0.0, now + Duration::from_millis(100));
        assert!(later > 0.5 && later < 0.8);
        assert!(meter.read(0.0, now + Duration::from_secs(1)) < 0.01);
    }
    #[test]
    fn dropping_test_revokes_capture_and_meter_consumes_peak() {
        let shared = Arc::new(Shared::default());
        shared.peak.store(0.5_f32.to_bits(), Ordering::Relaxed);
        let test = MicrophoneTest(shared.clone());
        assert_eq!(test.level(), 0.5);
        assert!(test.level() >= 0.49);
        drop(test);
        assert!(shared.stopped.load(Ordering::Acquire));
    }

    #[test]
    fn cancelling_while_old_streams_close_never_opens_new_devices() {
        let shared = Arc::new(Shared::default());
        shared.stopped.store(true, Ordering::Release);
        let previous = Arc::new(AtomicUsize::new(2));
        // No backend/stream access occurs on this cancellation path.
        assert!(wait_and_monitor("missing", "missing", &shared, Some(previous)).is_ok());
    }
}
