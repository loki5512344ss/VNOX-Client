use super::pipeline::{audio_pipeline, error, video_pipeline};
use super::portal::PortalSession;
use crate::media::{AudioChoice, CaptureOptions, VideoFrame, audio_sources, validate_audio_choice};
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
    pub(in crate::media::capture) video: Arc<Mutex<Option<Arc<VideoFrame>>>>,
    pub(in crate::media::capture) video_tx: Arc<tokio::sync::broadcast::Sender<Arc<VideoFrame>>>,
    pub(in crate::media::capture) audio_tx:
        Arc<tokio::sync::broadcast::Sender<Arc<crate::media::AudioFrame>>>,
    pub(in crate::media::capture) audio: Arc<Mutex<f32>>,
    pub(in crate::media::capture) received_audio: Arc<AtomicBool>,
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
    pub fn subscribe_video(&self) -> tokio::sync::broadcast::Receiver<Arc<VideoFrame>> {
        self.video_tx.subscribe()
    }
    pub fn subscribe_audio(
        &self,
    ) -> tokio::sync::broadcast::Receiver<Arc<crate::media::AudioFrame>> {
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

#[cfg(test)]
mod test_support {
    include!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/unit/media__capture__test_support.rs"
    ));
}

#[cfg(test)]
mod tests {
    include!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/unit/media__capture__tests.rs"
    ));
}
