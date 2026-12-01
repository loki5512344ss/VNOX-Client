use super::{CaptureFeed, VideoFrame};

impl CaptureFeed {
    pub(in crate::media) fn fixture_video(&self, frame: VideoFrame) {
        let _ = self.video_tx.send(std::sync::Arc::new(frame));
    }

    pub(in crate::media) fn fixture_audio(&self, frame: super::super::AudioFrame) {
        let _ = self.audio_tx.send(std::sync::Arc::new(frame));
    }
}
