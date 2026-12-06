use super::streams::monitor;
use anyhow::Result;
use std::{
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering},
    },
    time::{Duration, Instant},
};

pub(super) struct Meter {
    pub(super) level: f32,
    pub(super) observed: Instant,
    pub(super) hold_until: Instant,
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
    pub(super) fn read(&mut self, peak: f32, now: Instant) -> f32 {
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
pub(super) struct Shared {
    pub(super) stopped: AtomicBool,
    pub(super) running: AtomicBool,
    pub(super) peak: AtomicU32,
    pub(super) denoise: AtomicBool,
    pub(super) volume: AtomicU32,
    pub(super) error: Mutex<Option<String>>,
    pub(super) meter: Mutex<Meter>,
}

/// A thirty-second local test, stopped immediately when its owner is dropped.
pub struct MicrophoneTest(pub(super) Arc<Shared>);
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

pub(super) fn wait_and_monitor(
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
