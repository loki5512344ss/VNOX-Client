//! UI-independent broadcast controller. User actions enqueue authenticated LNEx controls.
use super::{
    AudioFrame, CaptureFeed, VideoFrame,
    peer::{AudioTrack, IceServers, Peer, RemoteFeed, Signal, Tracks},
};
use crate::net::wire::{MediaControl, MediaEvent};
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
        super::peer::check_backend()?;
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
    pub fn on_event(&mut self, event: MediaEvent) -> Result<(), String> {
        if Some(event.channel_id.as_str()) != self.channel.as_deref()
            || event.share_id.len() > 64
            || event.sender_session_id.len() > 64
        {
            return Err("Media event is outside the active voice scope".into());
        }
        match event.action {
            START => {
                if self.available.len() >= 128 && !self.available.contains_key(&event.share_id) {
                    return Err("Too many broadcast announcements".into());
                }
                let share = AvailableShare {
                    id: event.share_id.clone(),
                    publisher_session: event.sender_session_id.clone(),
                    publisher_user: event.publisher_user_id,
                    application_audio: event.application_audio,
                    microphone: event.microphone,
                };
                if let Some(publisher) = &mut self.publisher
                    && publisher.id == event.share_id
                    && event.sender_session_id == self.session
                {
                    publisher.acknowledged = true;
                }
                self.available.insert(event.share_id, share);
            }
            STOP => {
                if let Some(share) = self.available.get(&event.share_id)
                    && share.publisher_session != event.sender_session_id
                {
                    return Err("Stop sender is not the publisher".into());
                }
                self.available.remove(&event.share_id);
                self.viewers.remove(&event.share_id);
                if self
                    .publisher
                    .as_ref()
                    .is_some_and(|p| p.id == event.share_id)
                {
                    self.publisher.take();
                }
            }
            WATCH => {
                if let Some(publisher) = &mut self.publisher
                    && publisher.id == event.share_id
                    && publisher.acknowledged
                    && event.sender_session_id != self.session
                {
                    if publisher.peers.len() >= 4 {
                        return Err("Viewer limit exceeded".into());
                    }
                    if !publisher.peers.contains_key(&event.sender_session_id) {
                        let peer = Peer::publisher_with_ice(publisher.tracks, &self.ice)?;
                        if let Some(frame) = &publisher.latest {
                            peer.push_video(frame)?;
                        }
                        peer.offer();
                        publisher.peers.insert(event.sender_session_id, peer);
                    }
                }
            }
            UNWATCH => {
                if let Some(publisher) = &mut self.publisher
                    && publisher.id == event.share_id
                {
                    publisher.peers.remove(&event.sender_session_id);
                }
                if self
                    .viewers
                    .get(&event.share_id)
                    .is_some_and(|v| v.share.publisher_session == event.sender_session_id)
                {
                    self.viewers.remove(&event.share_id);
                }
            }
            OFFER => {
                let viewer = self
                    .viewers
                    .get_mut(&event.share_id)
                    .ok_or("Unrequested broadcast offer rejected")?;
                if viewer.share.publisher_session != event.sender_session_id
                    || viewer.peer.is_some()
                {
                    return Err("Unexpected publisher or duplicate offer".into());
                }
                let mut peer = Peer::viewer_with_ice(
                    Tracks {
                        application_audio: viewer.share.application_audio,
                        microphone: viewer.share.microphone,
                    },
                    &self.ice,
                )?;
                peer.apply_offer(&event.body)?;
                for (mline, candidate) in viewer.pending_ice.drain(..) {
                    peer.add_ice(mline, &candidate)?;
                }
                viewer.peer = Some(peer);
            }
            ANSWER => {
                let publisher = self
                    .publisher
                    .as_mut()
                    .filter(|p| p.id == event.share_id)
                    .ok_or("No active publication for answer")?;
                publisher
                    .peers
                    .get_mut(&event.sender_session_id)
                    .ok_or("Unsubscribed answer rejected")?
                    .apply_answer(&event.body)?;
            }
            ICE => {
                if let Some(publisher) = self.publisher.as_mut().filter(|p| p.id == event.share_id)
                {
                    publisher
                        .peers
                        .get_mut(&event.sender_session_id)
                        .ok_or("Unsubscribed ICE rejected")?
                        .add_ice(event.mline_index, &event.body)?;
                } else {
                    let viewer = self
                        .viewers
                        .get_mut(&event.share_id)
                        .filter(|v| v.share.publisher_session == event.sender_session_id)
                        .ok_or("Unrequested ICE rejected")?;
                    if let Some(peer) = &mut viewer.peer {
                        peer.add_ice(event.mline_index, &event.body)?;
                    } else if viewer.pending_ice.len() < 64
                        && event.body.len() <= 2048
                        && event.mline_index <= 2
                    {
                        viewer.pending_ice.push((event.mline_index, event.body));
                    } else {
                        return Err("Too many early ICE candidates".into());
                    }
                }
            }
            _ => return Err("Unknown media event".into()),
        }
        Ok(())
    }
    /// Call frequently on the owning UI thread; samples remain bounded and nonblocking.
    pub fn tick(&mut self) {
        if self.publisher.as_ref().is_some_and(|p| {
            !p.acknowledged && p.started.elapsed() > std::time::Duration::from_secs(10)
        }) {
            self.stop_publishing();
            self.errors
                .push_back("Broadcast authorization timed out".into());
        }
        let expired: Vec<_> = self
            .viewers
            .iter()
            .filter(|(_, v)| {
                v.peer.is_none() && v.started.elapsed() > std::time::Duration::from_secs(20)
            })
            .map(|(id, _)| id.clone())
            .collect();
        for id in expired {
            self.unwatch(&id);
            if self.errors.len() < 8 {
                self.errors
                    .push_back("Broadcast connection timed out".into());
            }
        }

        let mut controls = Vec::new();
        let mut failures = Vec::new();
        if let Some(publisher) = &mut self.publisher {
            let mut new_video = false;
            loop {
                match publisher.video.try_recv() {
                    Ok(frame) => {
                        publisher.latest = Some(frame);
                        new_video = true;
                    }
                    Err(broadcast::error::TryRecvError::Lagged(_)) => continue,
                    _ => break,
                }
            }
            let mut audio = Vec::new();
            loop {
                match publisher.audio.try_recv() {
                    Ok(frame) => audio.push(frame),
                    Err(broadcast::error::TryRecvError::Lagged(_)) => continue,
                    _ => break,
                }
            }
            for (viewer, peer) in &publisher.peers {
                let result = (|| {
                    if new_video && let Some(frame) = &publisher.latest {
                        peer.push_video(frame)?;
                    }
                    for frame in &audio {
                        if publisher.tracks.application_audio {
                            peer.push_audio(AudioTrack::Application, frame)?;
                        }
                    }
                    while let Some(signal) = peer.poll()? {
                        controls.push((publisher.id.clone(), viewer.clone(), signal));
                    }
                    Ok::<_, String>(())
                })();
                if let Err(error) = result {
                    failures.push(error);
                }
            }
        }
        for (id, viewer) in &self.viewers {
            if let Some(peer) = &viewer.peer {
                loop {
                    match peer.poll() {
                        Ok(Some(signal)) => controls.push((
                            id.clone(),
                            viewer.share.publisher_session.clone(),
                            signal,
                        )),
                        Ok(None) => break,
                        Err(error) => {
                            failures.push(error);
                            break;
                        }
                    }
                }
            }
        }
        for (id, target, signal) in controls {
            if !self
                .publisher
                .as_ref()
                .is_some_and(|publisher| publisher.id == id)
                && !self.viewers.contains_key(&id)
            {
                continue;
            }
            match signal {
                Signal::Offer(body) => {
                    self.enqueue(OFFER, &id, &target, &body, 0, Tracks::default())
                }
                Signal::Answer(body) => {
                    self.enqueue(ANSWER, &id, &target, &body, 0, Tracks::default())
                }
                Signal::Ice { mline, candidate } => {
                    self.enqueue(ICE, &id, &target, &candidate, mline, Tracks::default())
                }
                Signal::Error(error) => failures.push(error),
            }
        }
        if !failures.is_empty() {
            self.stop();
            for error in failures {
                if self.errors.len() < 8 {
                    self.errors.push_back(error);
                }
            }
        }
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
    use super::*;
    #[test]
    fn signalling_overflow_discards_stale_offers_and_retains_stop() {
        let mut manager = BroadcastManager::default();
        manager.set_scope("publisher", Some("voice"));
        let feed = CaptureFeed::default();
        let id = manager
            .publish(&feed, Tracks::default())
            .expect("explicit publish");
        manager.outgoing.clear(); // START already handed to authenticated networking.
        for _ in 0..129 {
            manager.enqueue(
                ICE,
                &id,
                "viewer",
                "candidate:fixture",
                0,
                Tracks::default(),
            );
        }
        assert!(!manager.publication_pending());
        let controls: Vec<_> = manager.outgoing.drain(..).collect();
        assert_eq!(controls.len(), 1);
        assert_eq!(controls[0].action, STOP);
        assert_eq!(controls[0].share_id, id);
    }
    #[test]
    fn overflow_preserves_queued_cleanup_for_previous_lifecycle() {
        let mut manager = BroadcastManager::default();
        manager.set_scope("publisher", Some("voice"));
        let feed = CaptureFeed::default();
        let old = manager
            .publish(&feed, Tracks::default())
            .expect("first publish");
        manager.outgoing.clear();
        manager.stop_publishing();
        let new = manager
            .publish(&feed, Tracks::default())
            .expect("next publish");
        for _ in 0..127 {
            manager.enqueue(
                ICE,
                &new,
                "viewer",
                "candidate:fixture",
                0,
                Tracks::default(),
            );
        }
        let stops: std::collections::HashSet<_> = manager
            .outgoing
            .iter()
            .filter(|control| control.action == STOP)
            .map(|control| control.share_id.clone())
            .collect();
        assert!(stops.contains(&old) && stops.contains(&new));
        assert!(!manager.publication_pending());
    }
}
