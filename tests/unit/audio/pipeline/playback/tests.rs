use std::collections::VecDeque;
use std::sync::{Arc, Mutex, atomic::AtomicBool};

use super::render_if_started;
use crate::audio::playback::effects::EffectQueue;
use crate::audio::playback::media::MediaMixer;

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
