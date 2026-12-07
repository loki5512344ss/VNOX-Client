use super::{
    MAX_CONCURRENT_STREAMS, OPUS_RATE, Ordering, SoundEvent, SoundPlayer, scaled, to_device_buffer,
};

#[test]
fn device_buffer_duplicates_mono_across_channels() {
    let buffer = to_device_buffer(&[0.1, 0.2], OPUS_RATE, 2);
    assert_eq!(buffer, vec![0.1, 0.1, 0.2, 0.2]);
}

#[test]
fn device_buffer_resamples_to_the_device_rate() {
    let buffer = to_device_buffer(&vec![0.5; 4800], 24_000, 1);
    assert_eq!(buffer.len(), 2400);
}

#[test]
fn gain_scales_and_clamps() {
    assert_eq!(scaled(&[0.5, -0.5], 0.5), vec![0.25, -0.25]);
    assert_eq!(scaled(&[0.5], 7.0), vec![0.5]);
    assert_eq!(scaled(&[0.5], -1.0), vec![0.0]);
}

#[test]
fn concurrent_one_shot_streams_are_capped() {
    let player = SoundPlayer::default();
    player
        .active_streams
        .store(MAX_CONCURRENT_STREAMS, Ordering::SeqCst);
    // Over the cap the call returns immediately and leaves the counter unchanged.
    player.play(SoundEvent::Message, 1.0, None, "");
    assert_eq!(
        player.active_streams.load(Ordering::SeqCst),
        MAX_CONCURRENT_STREAMS
    );
}
