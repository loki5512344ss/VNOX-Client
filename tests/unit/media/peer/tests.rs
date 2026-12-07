use super::{AudioTrack, Peer, Signal, Tracks};
use crate::media::{AudioFrame, VideoFrame};
use std::sync::atomic::Ordering;

use std::time::{Duration, Instant};
fn forward(from: &Peer, to: &mut Peer) {
    while let Some(signal) = from.poll().expect("healthy peer") {
        match signal {
            Signal::Offer(sdp) => to.apply_offer(&sdp).expect("offer accepted"),
            Signal::Answer(sdp) => to.apply_answer(&sdp).expect("answer accepted"),
            Signal::Ice { mline, candidate } => {
                to.add_ice(mline, &candidate).expect("candidate accepted")
            }
            Signal::Error(error) => panic!("signalling failed: {error}"),
        }
    }
}
#[test]
fn two_peers_deliver_video_and_separate_application_and_microphone_tracks() {
    let tracks = Tracks {
        application_audio: true,
        microphone: true,
    };
    let mut publisher = Peer::publisher(tracks).expect("publisher");
    let mut viewer = Peer::viewer(tracks).expect("viewer");
    let frame = VideoFrame {
        width: 64,
        height: 48,
        rgba: [200, 50, 70, 255].repeat(64 * 48),
        timestamp_ns: None,
    };
    publisher.push_video(&frame).expect("fixture video");
    publisher.offer();
    let start = Instant::now();
    let mut index = 0usize;
    let mut app_pcm = Vec::new();
    let mut mic_pcm = Vec::new();
    while start.elapsed() < Duration::from_secs(12) {
        forward(&publisher, &mut viewer);
        forward(&viewer, &mut publisher);
        publisher.push_video(&frame).expect("video push");
        for (track, frequency) in [
            (AudioTrack::Application, 440.0f32),
            (AudioTrack::Microphone, 880.0f32),
        ] {
            let samples = (index..index + 960)
                .flat_map(|sample| {
                    let value =
                        (sample as f32 * frequency * std::f32::consts::TAU / 48_000.0).sin() * 0.3;
                    [value, value]
                })
                .collect();
            publisher
                .push_audio(
                    track,
                    &AudioFrame {
                        samples,
                        rate: 48_000,
                        channels: 2,
                    },
                )
                .expect("independent audio push");
        }
        index += 960;
        while let Some(frame) = viewer.remote.take_audio(AudioTrack::Application) {
            app_pcm.extend(frame.samples.into_iter().step_by(2));
        }
        while let Some(frame) = viewer.remote.take_audio(AudioTrack::Microphone) {
            mic_pcm.extend(frame.samples.into_iter().step_by(2));
        }
        if viewer.remote.video_frames.load(Ordering::Relaxed) >= 3
            && app_pcm.len() > 24_000
            && mic_pcm.len() > 24_000
        {
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(
        publisher.connected() && viewer.connected(),
        "DTLS/ICE connection established"
    );
    let received = viewer
        .remote
        .take_video()
        .expect("actual decoded remote video");
    assert_eq!((received.width, received.height), (64, 48));
    assert!((i32::from(received.rgba[0]) - 200).abs() < 20);
    assert!(
        app_pcm.len() > 24_000 && mic_pcm.len() > 24_000,
        "both distinct Opus tracks delivered"
    );
    let frequency = |pcm: &[f32]| {
        pcm.windows(2)
            .filter(|pair| pair[0] < 0.0 && pair[1] >= 0.0)
            .count() as f32
            * 48_000.0
            / pcm.len() as f32
    };
    let app_frequency = frequency(&app_pcm);
    let mic_frequency = frequency(&mic_pcm);
    assert!(
        (app_frequency - 440.0).abs() < 60.0,
        "app frequency {app_frequency}"
    );
    assert!(
        (mic_frequency - 880.0).abs() < 100.0,
        "microphone frequency {mic_frequency}"
    );
    assert!(
        publisher
            .push_audio(
                AudioTrack::Application,
                &AudioFrame {
                    samples: vec![f32::NAN],
                    rate: 48_000,
                    channels: 1
                }
            )
            .is_err()
    );
}
#[test]
fn unrequested_audio_track_cannot_be_enabled_by_push() {
    let publisher = Peer::publisher(Tracks::default()).expect("publisher");
    let pcm = AudioFrame {
        samples: vec![0.0; 960],
        rate: 48_000,
        channels: 1,
    };
    assert!(publisher.push_audio(AudioTrack::Microphone, &pcm).is_err());
    assert!(publisher.push_audio(AudioTrack::Application, &pcm).is_err());
}
