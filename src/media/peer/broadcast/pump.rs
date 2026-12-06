use super::{ANSWER, AudioTrack, BroadcastManager, ICE, OFFER, Signal, Tracks};
use tokio::sync::broadcast;

impl BroadcastManager {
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
}
