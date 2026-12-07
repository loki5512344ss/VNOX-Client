use super::{
    buffering::{CAPACITY, FRAME, HIGH_WATER, InputResampler, MonitorQueue, PREFILL, Playback},
    runtime::{Meter, Shared, wait_and_monitor},
};
use crate::audio::processing::config::OPUS_RATE;
use std::{
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    time::{Duration, Instant},
};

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
use super::MicrophoneTest;
