use crate::media::{AudioFrame, VideoFrame};
use std::sync::{Arc, Mutex, atomic::AtomicU64};

#[derive(Clone, Copy, Debug, Default)]
pub struct Tracks {
    pub application_audio: bool,
    pub microphone: bool,
}
#[derive(Debug)]
pub enum Signal {
    Offer(String),
    Answer(String),
    Ice { mline: u32, candidate: String },
    Error(String),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AudioTrack {
    Application,
    Microphone,
}
#[derive(Clone, Default)]
pub struct RemoteFeed {
    pub(super) video: Arc<Mutex<Option<Arc<VideoFrame>>>>,
    pub(super) app: Arc<Mutex<std::collections::VecDeque<AudioFrame>>>,
    pub(super) mic: Arc<Mutex<std::collections::VecDeque<AudioFrame>>>,
    pub video_frames: Arc<AtomicU64>,
    pub application_samples: Arc<AtomicU64>,
    pub microphone_samples: Arc<AtomicU64>,
}
impl RemoteFeed {
    pub fn take_video(&self) -> Option<Arc<VideoFrame>> {
        self.video.lock().ok()?.take()
    }
    pub fn take_audio(&self, track: AudioTrack) -> Option<AudioFrame> {
        match track {
            AudioTrack::Application => self.app.lock().ok()?.pop_front(),
            AudioTrack::Microphone => self.mic.lock().ok()?.pop_front(),
        }
    }
}

/// Explicit administrator-configured ICE services. Empty means host candidates only.
#[derive(Clone, Debug, Default)]
pub struct IceServers {
    pub stun: Option<String>,
    pub turn: Option<String>,
}
impl IceServers {
    pub fn validate(&self) -> Result<(), String> {
        if self.stun.as_ref().is_some_and(|uri| {
            !uri.starts_with("stun://")
                || uri.len() > 2048
                || uri.len() <= 7
                || uri.chars().any(char::is_whitespace)
        }) || self.turn.as_ref().is_some_and(|uri| {
            !(uri.starts_with("turn://") || uri.starts_with("turns://"))
                || uri.len() > 2048
                || uri.len() <= 7
                || uri.chars().any(char::is_whitespace)
        }) {
            return Err("Invalid explicitly configured ICE server URI".into());
        }
        Ok(())
    }
}
