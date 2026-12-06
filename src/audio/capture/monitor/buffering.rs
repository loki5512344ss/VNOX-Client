use crate::audio::processing::config::OPUS_RATE;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};

pub(super) const FRAME: usize = 480;
pub(super) const PREFILL: usize = OPUS_RATE as usize / 50; // 20 ms absorbs callback scheduling variation.
pub(super) const HIGH_WATER: usize = OPUS_RATE as usize / 25; // Trim at 40 ms, never accumulate old speech.
pub(super) const CAPACITY: usize = OPUS_RATE as usize * 60 / 1000;

/// One producer, one consumer. Only the consumer advances `read`; a full writer drops new
/// samples. Slots are atomic as well, so no unsafe shared memory or realtime mutex is needed.
pub(super) struct MonitorQueue {
    samples: Box<[AtomicU32]>,
    read: AtomicUsize,
    write: AtomicUsize,
    overrun: AtomicBool,
}
impl MonitorQueue {
    pub(super) fn new(capacity: usize) -> Self {
        Self {
            samples: (0..capacity).map(|_| AtomicU32::new(0)).collect(),
            read: AtomicUsize::new(0),
            write: AtomicUsize::new(0),
            overrun: AtomicBool::new(false),
        }
    }
    pub(super) fn push(&self, sample: f32) -> bool {
        let write = self.write.load(Ordering::Relaxed);
        if write.wrapping_sub(self.read.load(Ordering::Acquire)) >= self.samples.len() {
            self.overrun.store(true, Ordering::Release);
            return false;
        }
        self.samples[write % self.samples.len()].store(sample.to_bits(), Ordering::Relaxed);
        self.write.store(write.wrapping_add(1), Ordering::Release);
        true
    }
    pub(super) fn pop(&self) -> Option<f32> {
        let read = self.read.load(Ordering::Relaxed);
        if read == self.write.load(Ordering::Acquire) {
            return None;
        }
        let sample =
            f32::from_bits(self.samples[read % self.samples.len()].load(Ordering::Relaxed));
        self.read.store(read.wrapping_add(1), Ordering::Release);
        Some(sample)
    }
    pub(super) fn len(&self) -> usize {
        self.write
            .load(Ordering::Acquire)
            .wrapping_sub(self.read.load(Ordering::Acquire))
    }
    pub(super) fn trim_to(&self, target: usize) {
        let read = self.read.load(Ordering::Relaxed);
        let count = self.write.load(Ordering::Acquire).wrapping_sub(read);
        if count > target {
            self.read
                .store(read.wrapping_add(count - target), Ordering::Release);
        }
    }
}

/// Rational phase survives callback boundaries, including non-integral 44.1/48 kHz ratios.
pub(super) struct InputResampler {
    from: u64,
    to: u64,
    index: u64,
    next: u64,
    previous: Option<f32>,
}
impl InputResampler {
    pub(super) fn new(from: u32, to: u32) -> Self {
        Self {
            from: from.into(),
            to: to.into(),
            index: 0,
            next: 0,
            previous: None,
        }
    }
    pub(super) fn sample(&mut self, value: f32, mut emit: impl FnMut(f32)) {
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

pub(super) struct Playback {
    current: f32,
    next: f32,
    phase: f64,
    pub(super) started: bool,
    gain: f32,
    last: f32,
    filtered_depth: f64,
    pub(super) underruns: usize,
    pub(super) trims: usize,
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
    pub(super) fn render(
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
