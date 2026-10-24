use serde::{Deserialize, Serialize};

/// A selected audio endpoint is identified by its stable PipeWire object serial,
/// not a reusable node ID. There is deliberately no default-device choice.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AudioChoice {
    Disabled,
    Application(u64),
    System(u64),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AudioKind {
    Application,
    System,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AudioSource {
    pub serial: u64,
    pub name: String,
    pub kind: AudioKind,
}

/// Local preview limits. Microphone configuration is intentionally absent.
#[derive(Debug, Clone, Copy)]
pub struct CaptureOptions {
    pub audio: AudioChoice,
    pub max_width: u32,
    pub max_height: u32,
    pub max_fps: u32,
}

impl Default for CaptureOptions {
    fn default() -> Self {
        Self {
            audio: AudioChoice::Disabled,
            max_width: 1920,
            max_height: 1080,
            max_fps: 30,
        }
    }
}

impl CaptureOptions {
    pub fn validate(&self) -> Result<(), String> {
        if !(1..=1920).contains(&self.max_width)
            || !(1..=1080).contains(&self.max_height)
            || !(1..=30).contains(&self.max_fps)
        {
            return Err("Preview must fit within 1920×1080 at 1–30 frames/s.".into());
        }
        Ok(())
    }
}

/// Tightly packed RGBA pixels; no PipeWire/GStreamer memory escapes a callback.
#[derive(Clone)]
pub struct VideoFrame {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
    pub timestamp_ns: Option<u64>,
}

impl VideoFrame {
    pub fn validate(&self) -> Result<(), String> {
        let expected = (self.width as usize)
            .checked_mul(self.height as usize)
            .and_then(|pixels| pixels.checked_mul(4));
        if self.width == 0
            || self.height == 0
            || self.width > 1920
            || self.height > 1080
            || expected != Some(self.rgba.len())
        {
            return Err("Invalid preview frame dimensions or payload.".into());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preview_defaults_to_no_audio_and_rejects_unbounded_frames() {
        assert_eq!(CaptureOptions::default().audio, AudioChoice::Disabled);
        assert!(
            CaptureOptions {
                max_width: u32::MAX,
                ..Default::default()
            }
            .validate()
            .is_err()
        );
        assert!(
            VideoFrame {
                width: u32::MAX,
                height: u32::MAX,
                rgba: vec![],
                timestamp_ns: None
            }
            .validate()
            .is_err()
        );
    }
}

/// One bounded independent PCM source, ready for an Opus track.
#[derive(Clone, Debug)]
pub struct AudioFrame {
    pub samples: Vec<f32>,
    pub rate: u32,
    pub channels: u16,
}
impl AudioFrame {
    pub fn validate(&self) -> Result<(), String> {
        if self.rate != 48_000
            || !(1..=2).contains(&self.channels)
            || self.samples.len() > 48_000 * 2
            || self.samples.is_empty()
            || !self
                .samples
                .len()
                .is_multiple_of(usize::from(self.channels))
            || self.samples.iter().any(|sample| !sample.is_finite())
        {
            return Err("Invalid or unbounded PCM frame".into());
        }
        Ok(())
    }
}
