use super::{
    Arc, CaptureFeed, CaptureOptions, CaptureSession, Duration, Instant, VideoFrame,
    audio_pipeline, gst, video_pipeline,
};

#[test]
fn silent_unavailable_source_times_out_and_drop_clears_preview() {
    let feed = CaptureFeed::default();
    *feed.video.lock().expect("frame lock") = Some(Arc::new(VideoFrame {
        width: 1,
        height: 1,
        rgba: vec![1, 2, 3, 255],
        timestamp_ns: None,
    }));
    *feed.audio.lock().expect("level lock") = 0.5;
    let session = CaptureSession {
        pipelines: Vec::new(),
        portal: None,
        feed: feed.clone(),
        started: Instant::now() - Duration::from_secs(11),
        expects_audio: true,
    };
    assert!(
        session
            .check()
            .expect_err("no audio was received")
            .contains("no fallback")
    );
    drop(session);
    assert!(feed.take_frame().is_none());
    assert_eq!(feed.audio_level(), 0.0);
}

#[test]
fn synthetic_video_and_audio_reach_bounded_owned_sinks() {
    gst::init().expect("GStreamer initialization");
    let feed = CaptureFeed::default();
    let source = gst::ElementFactory::make("videotestsrc")
        .property("num-buffers", 3i32)
        .build()
        .expect("fixture");
    let video = video_pipeline(
        source,
        &feed,
        CaptureOptions {
            max_width: 64,
            max_height: 48,
            ..Default::default()
        },
    )
    .expect("video pipeline");
    let source = gst::ElementFactory::make("audiotestsrc")
        .property("num-buffers", 3i32)
        .build()
        .expect("fixture");
    let audio = audio_pipeline(source, &feed).expect("audio pipeline");
    for pipeline in [&video, &audio] {
        pipeline
            .set_state(gst::State::Playing)
            .expect("play fixture");
        let message = pipeline
            .bus()
            .expect("bus")
            .timed_pop_filtered(
                gst::ClockTime::from_seconds(5),
                &[gst::MessageType::Eos, gst::MessageType::Error],
            )
            .expect("fixture completes");
        pipeline.set_state(gst::State::Null).expect("stop fixture");
        assert!(
            matches!(message.view(), gst::MessageView::Eos(..)),
            "{message:?}"
        );
    }
    let frame = feed.take_frame().expect("actual fixture frame");
    frame.validate().expect("bounded frame");
    assert!(frame.width <= 64 && frame.height <= 48);
    assert!(feed.audio_level() > 0.01);
}
use gstreamer::prelude::ElementExt;
