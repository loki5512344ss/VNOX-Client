//! UI-independent broadcast controller. User actions enqueue authenticated LNEx controls.
mod events;
mod pump;

use crate::media::{
    AudioFrame, CaptureFeed, VideoFrame,
    peer::{AudioTrack, IceServers, Peer, RemoteFeed, Signal, Tracks},
};
use crate::proto::wire::MediaControl;
use std::{
    collections::{HashMap, VecDeque},
    sync::Arc,
};
use tokio::sync::broadcast;

const START: u32 = 1;
const STOP: u32 = 2;
const WATCH: u32 = 3;
const UNWATCH: u32 = 4;
const OFFER: u32 = 5;
const ANSWER: u32 = 6;
const ICE: u32 = 7;
#[derive(Clone, Debug)]
pub struct AvailableShare {
    pub id: String,
    pub publisher_session: String,
    pub publisher_user: String,
    pub application_audio: bool,
    pub microphone: bool,
}
struct Publisher {
    id: String,
    tracks: Tracks,
    acknowledged: bool,
    started: std::time::Instant,
    video: broadcast::Receiver<Arc<VideoFrame>>,
    audio: broadcast::Receiver<Arc<AudioFrame>>,
    latest: Option<Arc<VideoFrame>>,
    peers: HashMap<String, Peer>,
}
struct Viewer {
    share: AvailableShare,
    peer: Option<Peer>,
    pending_ice: Vec<(u32, String)>,
    started: std::time::Instant,
}
#[derive(Default)]
pub struct BroadcastManager {
    session: String,
    channel: Option<String>,
    available: HashMap<String, AvailableShare>,
    publisher: Option<Publisher>,
    viewers: HashMap<String, Viewer>,
    outgoing: VecDeque<MediaControl>,
    errors: VecDeque<String>,
    ice: IceServers,
}
impl BroadcastManager {
    pub fn configure_ice(&mut self, ice: IceServers) -> Result<(), String> {
        ice.validate()?;
        if self.publisher.is_some() || !self.viewers.is_empty() {
            return Err("Stop broadcasts before changing ICE services".into());
        }
        self.ice = ice;
        Ok(())
    }
    /// Called after authenticated session/voice membership changes; revokes local peers first.
    pub fn set_scope(&mut self, session: &str, channel: Option<&str>) {
        if self.session == session && self.channel.as_deref() == channel {
            return;
        }
        self.stop();
        self.outgoing.clear();
        self.available.clear();
        self.session = session.into();
        self.channel = channel.map(str::to_owned);
        if self.channel.is_some() {
            self.enqueue(WATCH, "", "", "", 0, Tracks::default());
        }
    }
    /// Explicit user publication only. A portal preview alone never calls this method.
    pub fn publish(&mut self, feed: &CaptureFeed, tracks: Tracks) -> Result<String, String> {
        if self.channel.is_none() || self.session.is_empty() {
            return Err("Join a voice channel before broadcasting".into());
        }
        if self.publisher.is_some() {
            return Err("A broadcast is already active".into());
        }
        if self.outgoing.len() >= 120 {
            return Err(
                "Media signalling congested; wait before starting another broadcast".into(),
            );
        }
        crate::media::peer::check_backend()?;
        let id = uuid::Uuid::new_v4().to_string();
        self.publisher = Some(Publisher {
            id: id.clone(),
            tracks,
            acknowledged: false,
            started: std::time::Instant::now(),
            video: feed.subscribe_video(),
            audio: feed.subscribe_audio(),
            latest: None,
            peers: HashMap::new(),
        });
        self.enqueue(START, &id, "", "", 0, tracks);
        Ok(id)
    }
    pub fn stop_publishing(&mut self) {
        if let Some(publisher) = self.publisher.take() {
            self.enqueue(STOP, &publisher.id, "", "", 0, publisher.tracks);
        }
    }
    /// Explicit receiver consent; no automatic incoming peer or speaker playback.
    pub fn watch(&mut self, id: &str) -> Result<(), String> {
        if self.viewers.contains_key(id) {
            return Ok(());
        }
        if self.outgoing.len() >= 120 {
            return Err(
                "Media signalling congested; wait before starting another broadcast".into(),
            );
        }
        if self.viewers.len() >= 4 {
            return Err("At most four broadcasts may be viewed at once".into());
        }
        let share = self
            .available
            .get(id)
            .ok_or("Broadcast is no longer available")?
            .clone();
        if share.publisher_session == self.session {
            return Err("Cannot watch your own broadcast".into());
        }
        self.viewers.insert(
            id.into(),
            Viewer {
                share,
                peer: None,
                pending_ice: Vec::new(),
                started: std::time::Instant::now(),
            },
        );
        self.enqueue(WATCH, id, "", "", 0, Tracks::default());
        Ok(())
    }
    pub fn unwatch(&mut self, id: &str) {
        if self.viewers.remove(id).is_some() {
            self.enqueue(UNWATCH, id, "", "", 0, Tracks::default());
        }
    }
    pub fn stop(&mut self) {
        self.stop_publishing();
        let ids: Vec<_> = self.viewers.keys().cloned().collect();
        for id in ids {
            self.unwatch(&id);
        }
    }
    pub fn shares(&self) -> Vec<AvailableShare> {
        let mut shares: Vec<_> = self.available.values().cloned().collect();
        shares.sort_by(|a, b| a.id.cmp(&b.id));
        shares
    }
    pub fn is_watching(&self, id: &str) -> bool {
        self.viewers.contains_key(id)
    }
    pub fn publication_pending(&self) -> bool {
        self.publisher.is_some()
    }
    pub fn publishing(&self) -> bool {
        self.publisher
            .as_ref()
            .is_some_and(|publisher| publisher.acknowledged)
    }
    pub fn viewer_count(&self) -> usize {
        self.publisher
            .as_ref()
            .map(|p| p.peers.values().filter(|peer| peer.connected()).count())
            .unwrap_or(0)
    }
    pub fn remote_feed(&self, id: &str) -> Option<RemoteFeed> {
        Some(self.viewers.get(id)?.peer.as_ref()?.remote.clone())
    }
    pub fn take_control(&mut self) -> Option<MediaControl> {
        self.outgoing.pop_front()
    }
    pub fn take_error(&mut self) -> Option<String> {
        self.errors.pop_front()
    }
    /// Existing voice capture supplies this only when explicitly enabled and unmuted.
    pub fn push_microphone(&self, frame: &AudioFrame) -> Result<(), String> {
        if let Some(publisher) = &self.publisher {
            if !publisher.tracks.microphone {
                return Ok(());
            }
            for peer in publisher.peers.values() {
                peer.push_audio(AudioTrack::Microphone, frame)?;
            }
        }
        Ok(())
    }
    fn enqueue(
        &mut self,
        action: u32,
        id: &str,
        target: &str,
        body: &str,
        mline_index: u32,
        tracks: Tracks,
    ) {
        if let Some(channel) = &self.channel {
            if self.outgoing.len() >= 128 {
                if self.errors.len() < 8 {
                    self.errors
                        .push_back("Media signalling queue overflow; broadcast stopped".into());
                }
                let mut cleanup: Vec<_> = self
                    .outgoing
                    .iter()
                    .filter(|control| matches!(control.action, STOP | UNWATCH))
                    .map(|control| (control.action, control.share_id.clone()))
                    .collect();
                if let Some(publisher) = self.publisher.take() {
                    cleanup.push((STOP, publisher.id));
                }
                cleanup.extend(self.viewers.drain().map(|(id, _)| (UNWATCH, id)));
                if matches!(action, STOP | UNWATCH)
                    && !cleanup
                        .iter()
                        .any(|(kind, share)| *kind == action && share == id)
                {
                    cleanup.push((action, id.into()));
                }
                cleanup.sort();
                cleanup.dedup();
                self.outgoing.clear();
                for (action, share_id) in cleanup {
                    self.outgoing.push_back(MediaControl {
                        action,
                        channel_id: channel.clone(),
                        share_id,
                        ..Default::default()
                    });
                }
                return;
            }
            self.outgoing.push_back(MediaControl {
                action,
                channel_id: channel.clone(),
                share_id: id.into(),
                target_session_id: target.into(),
                body: body.into(),
                mline_index,
                application_audio: tracks.application_audio,
                microphone: tracks.microphone,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    include!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/unit/media__broadcast__tests.rs"
    ));
}
