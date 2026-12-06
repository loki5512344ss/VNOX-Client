mod audio;
mod video;

pub(super) use audio::audio_pipeline;
pub(in crate::media) use video::copy_video;
pub(super) use video::video_pipeline;

pub(super) fn error(e: impl std::fmt::Display) -> String {
    e.to_string()
}
