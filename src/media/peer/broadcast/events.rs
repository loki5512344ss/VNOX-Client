use super::{
    ANSWER, AvailableShare, BroadcastManager, ICE, OFFER, Peer, START, STOP, Tracks, UNWATCH, WATCH,
};
use crate::proto::types::MediaEvent;

impl BroadcastManager {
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
}
