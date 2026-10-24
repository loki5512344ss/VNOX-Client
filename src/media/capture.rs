use super::portal::PortalSession;
use super::{AudioChoice, CaptureOptions, VideoFrame, audio_sources, validate_audio_choice};
use gst::prelude::*;
use gstreamer as gst;
use std::{
    os::fd::AsRawFd,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

/// Latest owned preview frame and selected audio level; queues never grow.
#[derive(Clone)]
pub struct CaptureFeed {
    video: Arc<Mutex<Option<Arc<VideoFrame>>>>,
    video_tx: Arc<tokio::sync::broadcast::Sender<Arc<VideoFrame>>>,
    audio_tx: Arc<tokio::sync::broadcast::Sender<Arc<super::AudioFrame>>>,
    audio: Arc<Mutex<f32>>,
    received_audio: Arc<AtomicBool>,
}
impl Default for CaptureFeed {
    fn default() -> Self {
        Self {
            video: Arc::default(),
            audio: Arc::default(),
            received_audio: Arc::default(),
            video_tx: Arc::new(tokio::sync::broadcast::channel(2).0),
            audio_tx: Arc::new(tokio::sync::broadcast::channel(8).0),
        }
    }
}
impl CaptureFeed {
    #[cfg(test)]
    pub(super) fn fixture_video(&self, frame: VideoFrame) {
        let _ = self.video_tx.send(Arc::new(frame));
    }
    #[cfg(test)]
    pub(super) fn fixture_audio(&self, frame: super::AudioFrame) {
        let _ = self.audio_tx.send(Arc::new(frame));
    }
    pub fn subscribe_video(&self) -> tokio::sync::broadcast::Receiver<Arc<VideoFrame>> {
        self.video_tx.subscribe()
    }
    pub fn subscribe_audio(&self) -> tokio::sync::broadcast::Receiver<Arc<super::AudioFrame>> {
        self.audio_tx.subscribe()
    }
    pub fn take_frame(&self) -> Option<Arc<VideoFrame>> {
        self.video.lock().ok()?.take()
    }
    pub fn audio_level(&self) -> f32 {
        self.audio.lock().map(|v| *v).unwrap_or(0.0)
    }
}

/// Live local capture. Dropping it stops both pipelines and revokes portal access.
pub struct CaptureSession {
    pipelines: Vec<gst::Pipeline>,
    portal: Option<PortalSession>,
    pub feed: CaptureFeed,
    started: Instant,
    expects_audio: bool,
}

pub fn check_backend() -> Result<(), String> {
    gst::init().map_err(error)?;
    for name in [
        "pipewiresrc",
        "videoconvert",
        "videoscale",
        "videorate",
        "audioconvert",
        "audioresample",
        "appsink",
    ] {
        if gst::ElementFactory::find(name).is_none() {
            return Err(format!(
                "Missing GStreamer plugin: {name}. Install the PipeWire and base plugins."
            ));
        }
    }
    Ok(())
}

impl CaptureSession {
    pub async fn choose(options: CaptureOptions) -> Result<Self, String> {
        options.validate()?;
        check_backend()?;
        if options.audio != AudioChoice::Disabled {
            validate_audio_choice(options.audio, &audio_sources().await?)?;
        }
        let portal = PortalSession::choose().await?;
        Self::from_portal(portal, options)
    }

    fn from_portal(portal: PortalSession, options: CaptureOptions) -> Result<Self, String> {
        let feed = CaptureFeed::default();
        let mut session = Self {
            pipelines: Vec::new(),
            portal: Some(portal),
            feed,
            started: Instant::now(),
            expects_audio: options.audio != AudioChoice::Disabled,
        };
        let portal = session.portal.as_ref().ok_or("Missing portal session")?;
        let source = gst::ElementFactory::make("pipewiresrc")
            .property("fd", portal.remote.as_raw_fd())
            .build()
            .map_err(error)?;
        if let Some(serial) = portal.serial {
            source.set_property("target-object", serial.to_string());
        } else {
            source.set_property("path", portal.node.to_string());
        }
        strict_source(&source);
        source.set_property("keepalive-time", 500i32);
        let pipeline = video_pipeline(source, &session.feed, options)?;
        session.pipelines.push(pipeline);
        if let AudioChoice::Application(serial) | AudioChoice::System(serial) = options.audio {
            let source = gst::ElementFactory::make("pipewiresrc")
                .property("target-object", serial.to_string())
                .build()
                .map_err(error)?;
            strict_source(&source);
            // A monitor stream targets exactly this serial. It must neither move nor
            // connect to a default source if that application/device vanishes.
            let props = gst::Structure::builder("properties")
                .field("stream.capture.sink", true)
                .field("stream.monitor", true)
                .field("node.dont-reconnect", true)
                .field("node.dont-fallback", true)
                .field("node.dont-move", true)
                .field("media.name", "VNOX selected audio preview")
                .build();
            source.set_property("stream-properties", props);
            session
                .pipelines
                .push(audio_pipeline(source, &session.feed)?);
        }
        for pipeline in &session.pipelines {
            pipeline.set_state(gst::State::Playing).map_err(error)?;
        }
        Ok(session)
    }

    /// Polling drains bus errors and EOS. Callers must stop the session on Err.
    pub fn check(&self) -> Result<(), String> {
        if self.expects_audio
            && !self.feed.received_audio.load(Ordering::Relaxed)
            && self.started.elapsed() > Duration::from_secs(10)
        {
            return Err("Selected audio source produced no samples. Capture stopped; no fallback source was enabled.".into());
        }
        for pipeline in &self.pipelines {
            if let Some(bus) = pipeline.bus() {
                while let Some(message) = bus.pop() {
                    match message.view() {
                        gst::MessageView::Error(e) => {
                            return Err(format!("Capture stopped: {}", e.error()));
                        }
                        gst::MessageView::Eos(..) => {
                            return Err("Capture source closed. Choose it again to resume.".into());
                        }
                        _ => {}
                    }
                }
            }
        }
        Ok(())
    }
}

impl Drop for CaptureSession {
    fn drop(&mut self) {
        for pipeline in &self.pipelines {
            let _ = pipeline.set_state(gst::State::Null);
        }
        // The descriptor remains alive until all pipeline streams have stopped.
        drop(self.portal.take());
        if let Ok(mut frame) = self.feed.video.lock() {
            *frame = None;
        }
        if let Ok(mut level) = self.feed.audio.lock() {
            *level = 0.0;
        }
    }
}

fn strict_source(source: &gst::Element) {
    source.set_property_from_str("on-disconnect", "error");
    if source.find_property("dont-reconnect").is_some() {
        source.set_property("dont-reconnect", true);
    }
}

fn video_pipeline(
    source: gst::Element,
    feed: &CaptureFeed,
    options: CaptureOptions,
) -> Result<gst::Pipeline, String> {
    let sink = gstreamer_app::AppSink::builder()
        .max_buffers(1)
        .drop(true)
        .sync(false)
        .build();
    let latest = feed.video.clone();
    let tx = feed.video_tx.clone();
    sink.set_callbacks(
        gstreamer_app::AppSinkCallbacks::builder()
            .new_sample(move |sink| {
                let sample = sink.pull_sample().map_err(|_| gst::FlowError::Eos)?;
                let frame = Arc::new(copy_video(&sample).map_err(|_| gst::FlowError::Error)?);
                let _ = tx.send(frame.clone());
                *latest.lock().map_err(|_| gst::FlowError::Error)? = Some(frame);
                Ok(gst::FlowSuccess::Ok)
            })
            .build(),
    );
    let convert = gst::ElementFactory::make("videoconvert")
        .build()
        .map_err(error)?;
    let scale = gst::ElementFactory::make("videoscale")
        .build()
        .map_err(error)?;
    let rate = gst::ElementFactory::make("videorate")
        .property("drop-only", true)
        .build()
        .map_err(error)?;
    let caps: gst::Caps = format!(
        "video/x-raw,format=RGBA,width=[1,{}],height=[1,{}],framerate=[1/1,{}/1]",
        options.max_width, options.max_height, options.max_fps
    )
    .parse()
    .map_err(error)?;
    let filter = gst::ElementFactory::make("capsfilter")
        .property("caps", caps)
        .build()
        .map_err(error)?;
    let pipeline = gst::Pipeline::new();
    let elements = [&source, &convert, &scale, &rate, &filter, sink.upcast_ref()];
    pipeline.add_many(elements).map_err(error)?;
    gst::Element::link_many(elements).map_err(error)?;
    Ok(pipeline)
}

pub(super) fn copy_video(sample: &gst::Sample) -> Result<VideoFrame, String> {
    let caps = sample.caps().ok_or("Missing video caps")?;
    let info = gstreamer_video::VideoInfo::from_caps(caps).map_err(error)?;
    if info.format() != gstreamer_video::VideoFormat::Rgba
        || info.width() > 1920
        || info.height() > 1080
    {
        return Err("Unbounded or invalid video frame".into());
    }
    let buffer = sample.buffer().ok_or("Missing video buffer")?;
    let frame =
        gstreamer_video::VideoFrameRef::from_buffer_ref_readable(buffer, &info).map_err(error)?;
    use gstreamer_video::prelude::VideoFrameExt;
    let stride = usize::try_from(frame.plane_stride()[0]).map_err(error)?;
    let bytes = frame.plane_data(0).map_err(error)?;
    let width = info.width() as usize * 4;
    let height = info.height() as usize;
    if stride < width
        || bytes.len()
            < stride
                .saturating_mul(height.saturating_sub(1))
                .saturating_add(width)
    {
        return Err("Invalid video stride".into());
    }
    let mut rgba = Vec::with_capacity(width * height);
    for row in 0..height {
        rgba.extend_from_slice(&bytes[row * stride..row * stride + width]);
    }
    let result = VideoFrame {
        width: info.width(),
        height: info.height(),
        rgba,
        timestamp_ns: buffer.pts().map(|v| v.nseconds()),
    };
    result.validate()?;
    Ok(result)
}

fn audio_pipeline(source: gst::Element, feed: &CaptureFeed) -> Result<gst::Pipeline, String> {
    let sink = gstreamer_app::AppSink::builder()
        .max_buffers(2)
        .drop(true)
        .sync(false)
        .build();
    let level = feed.audio.clone();
    let received = feed.received_audio.clone();
    let tx = feed.audio_tx.clone();
    sink.set_callbacks(
        gstreamer_app::AppSinkCallbacks::builder()
            .new_sample(move |sink| {
                let sample = sink.pull_sample().map_err(|_| gst::FlowError::Eos)?;
                let map = sample
                    .buffer()
                    .ok_or(gst::FlowError::Error)?
                    .map_readable()
                    .map_err(|_| gst::FlowError::Error)?;
                if map.len() > 48_000 * 8 {
                    return Err(gst::FlowError::Error);
                }
                let mut samples = Vec::with_capacity(map.len() / 4);
                let mut sum = 0.0f64;
                let mut count = 0u32;
                for bytes in map.as_slice().as_chunks::<4>().0 {
                    let value = f32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
                    if value.is_finite() {
                        samples.push(value);
                        sum += f64::from(value) * f64::from(value);
                        count += 1;
                    }
                }
                let _ = tx.send(Arc::new(super::AudioFrame {
                    samples,
                    rate: 48_000,
                    channels: 2,
                }));
                received.store(true, Ordering::Relaxed);
                *level.lock().map_err(|_| gst::FlowError::Error)? = if count == 0 {
                    0.0
                } else {
                    (sum / f64::from(count)).sqrt().min(1.0) as f32
                };
                Ok(gst::FlowSuccess::Ok)
            })
            .build(),
    );
    let convert = gst::ElementFactory::make("audioconvert")
        .build()
        .map_err(error)?;
    let resample = gst::ElementFactory::make("audioresample")
        .build()
        .map_err(error)?;
    let caps = gst::Caps::builder("audio/x-raw")
        .field("format", "F32LE")
        .field("rate", 48_000i32)
        .field("channels", 2i32)
        .field("layout", "interleaved")
        .build();
    let filter = gst::ElementFactory::make("capsfilter")
        .property("caps", caps)
        .build()
        .map_err(error)?;
    let pipeline = gst::Pipeline::new();
    let elements = [&source, &convert, &resample, &filter, sink.upcast_ref()];
    pipeline.add_many(elements).map_err(error)?;
    gst::Element::link_many(elements).map_err(error)?;
    Ok(pipeline)
}
fn error(e: impl std::fmt::Display) -> String {
    e.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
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
}
