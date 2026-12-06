//! Established ICE/DTLS-SRTP transport via GStreamer webrtcbin, with independent tracks.
mod signaling;
mod tracks;
mod types;

use gst::prelude::*;
use gstreamer as gst;
use gstreamer_webrtc as rtc;
use std::sync::{Mutex, mpsc};
use tracks::{add_sender, receive};
pub use types::{AudioTrack, IceServers, RemoteFeed, Signal, Tracks};

/// One directed publisher/viewer connection. The authenticated gateway routes its signals.
pub struct Peer {
    pipeline: gst::Pipeline,
    rtc: gst::Element,
    video: Option<gstreamer_app::AppSrc>,
    app: Option<gstreamer_app::AppSrc>,
    mic: Option<gstreamer_app::AppSrc>,
    events: mpsc::Receiver<Signal>,
    tx: mpsc::SyncSender<Signal>,
    pub remote: RemoteFeed,
    remote_set: bool,
    started: std::time::Instant,
    pending_ice: Vec<(u32, String)>,
    app_time: Mutex<Option<u64>>,
    mic_time: Mutex<Option<u64>>,
}

pub fn check_backend() -> Result<(), String> {
    gst::init().map_err(error)?;
    for plugin in [
        "webrtcbin",
        "nicesrc",
        "nicesink",
        "dtlssrtpenc",
        "dtlssrtpdec",
        "vp8enc",
        "vp8dec",
        "rtpvp8pay",
        "rtpvp8depay",
        "opusenc",
        "opusdec",
        "rtpopuspay",
        "rtpopusdepay",
    ] {
        if gst::ElementFactory::find(plugin).is_none() {
            return Err(format!("Missing WebRTC plugin: {plugin}"));
        }
    }
    Ok(())
}
impl Peer {
    pub fn publisher(tracks: Tracks) -> Result<Self, String> {
        Self::new(true, tracks, &IceServers::default())
    }
    pub fn viewer(tracks: Tracks) -> Result<Self, String> {
        Self::new(false, tracks, &IceServers::default())
    }
    pub fn publisher_with_ice(tracks: Tracks, ice: &IceServers) -> Result<Self, String> {
        Self::new(true, tracks, ice)
    }
    pub fn viewer_with_ice(tracks: Tracks, ice: &IceServers) -> Result<Self, String> {
        Self::new(false, tracks, ice)
    }
    fn new(publisher: bool, tracks: Tracks, ice: &IceServers) -> Result<Self, String> {
        ice.validate()?;
        check_backend()?;
        let pipeline = gst::Pipeline::new();
        let rtc = gst::ElementFactory::make("webrtcbin")
            .name("transport")
            .build()
            .map_err(error)?;
        rtc.set_property_from_str("bundle-policy", "max-bundle");
        rtc.set_property("latency", 100u32);
        if let Some(uri) = &ice.stun {
            rtc.set_property("stun-server", uri);
        }
        if let Some(uri) = &ice.turn {
            rtc.set_property("turn-server", uri);
        }
        pipeline.add(&rtc).map_err(error)?;
        let (tx, events) = mpsc::sync_channel(64);
        let ice_tx = tx.clone();
        rtc.connect("on-ice-candidate", false, move |values| {
            if let (Ok(mline), Ok(candidate)) = (values[1].get::<u32>(), values[2].get::<String>())
            {
                let _ = ice_tx.try_send(Signal::Ice { mline, candidate });
            }
            None
        });
        let remote = RemoteFeed::default();
        if !publisher {
            let weak_pipeline = pipeline.downgrade();
            let feed = remote.clone();
            let receive_tx = tx.clone();
            rtc.connect_pad_added(move |_, pad| {
                if pad.direction() != gst::PadDirection::Src {
                    return;
                }
                if let Some(pipeline) = weak_pipeline.upgrade()
                    && let Err(error) = receive(&pipeline, pad, &feed, tracks)
                {
                    let _ = receive_tx.try_send(Signal::Error(error));
                }
            });
        }
        let video = if publisher {
            Some(add_sender(&pipeline, &rtc, 96, "screen-video", true)?)
        } else {
            None
        };
        let app = if publisher && tracks.application_audio {
            Some(add_sender(&pipeline, &rtc, 97, "application-audio", false)?)
        } else {
            None
        };
        let mic = if publisher && tracks.microphone {
            Some(add_sender(&pipeline, &rtc, 98, "microphone", false)?)
        } else {
            None
        };
        pipeline.set_state(gst::State::Playing).map_err(error)?;
        Ok(Self {
            pipeline,
            rtc,
            video,
            app,
            mic,
            events,
            tx,
            remote,
            remote_set: false,
            started: std::time::Instant::now(),
            pending_ice: Vec::new(),
            app_time: Mutex::new(None),
            mic_time: Mutex::new(None),
        })
    }
    pub fn poll(&self) -> Result<Option<Signal>, String> {
        if let Some(bus) = self.pipeline.bus() {
            while let Some(message) = bus.pop() {
                match message.view() {
                    gst::MessageView::Error(e) => return Err(format!("WebRTC: {}", e.error())),
                    gst::MessageView::Eos(..) => return Err("WebRTC stream closed".into()),
                    _ => {}
                }
            }
        }
        let state = self
            .rtc
            .property::<rtc::WebRTCPeerConnectionState>("connection-state");
        if self.started.elapsed() > std::time::Duration::from_secs(20)
            && state != rtc::WebRTCPeerConnectionState::Connected
        {
            return Err("WebRTC connection timed out".into());
        }
        if matches!(
            state,
            rtc::WebRTCPeerConnectionState::Failed | rtc::WebRTCPeerConnectionState::Closed
        ) {
            return Err("WebRTC peer disconnected".into());
        }
        Ok(self.events.try_recv().ok())
    }
    pub fn connected(&self) -> bool {
        self.rtc
            .property::<rtc::WebRTCPeerConnectionState>("connection-state")
            == rtc::WebRTCPeerConnectionState::Connected
    }
}
impl Drop for Peer {
    fn drop(&mut self) {
        let _ = self.pipeline.set_state(gst::State::Null);
    }
}

fn error(error: impl std::fmt::Display) -> String {
    error.to_string()
}

#[cfg(test)]
mod tests {
    include!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/unit/media__peer__tests.rs"
    ));
}
