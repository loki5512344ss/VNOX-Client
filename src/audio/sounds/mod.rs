//! Notification sounds: which events make a sound, settings, and the tones themselves.
//!
//! The tones are synthesized (see [`synth`]), so the repository carries no third-party audio
//! and no extra licence. Event selection is pure logic and is unit tested; playback lives in
//! [`player`].

mod player;
pub mod synth;

pub use player::SoundPlayer;

use serde::{Deserialize, Serialize};

/// Everything the client can announce with a sound.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SoundEvent {
    /// You entered a voice room.
    VoiceJoined,
    /// You left a voice room.
    VoiceLeft,
    PeerJoined,
    PeerLeft,
    /// A new message in a channel or conversation you are not looking at.
    Message,
    /// A message that mentions you.
    Mention,
    MicMuted,
    MicUnmuted,
    Deafened,
    Undeafened,
    Connected,
    ConnectionLost,
    Error,
}

/// The settings group an event belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SoundCategory {
    VoiceRoom,
    Messages,
    Mentions,
    /// Connection and error sounds follow only the master switch.
    System,
}

impl SoundEvent {
    pub fn category(self) -> SoundCategory {
        match self {
            Self::VoiceJoined
            | Self::VoiceLeft
            | Self::PeerJoined
            | Self::PeerLeft
            | Self::MicMuted
            | Self::MicUnmuted
            | Self::Deafened
            | Self::Undeafened => SoundCategory::VoiceRoom,
            Self::Message => SoundCategory::Messages,
            Self::Mention => SoundCategory::Mentions,
            Self::Connected | Self::ConnectionLost | Self::Error => SoundCategory::System,
        }
    }
}

/// User-facing sound preferences, persisted with the audio settings.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SoundSettings {
    /// Master switch.
    pub enabled: bool,
    /// 0 to 100.
    pub volume: f32,
    pub voice_room: bool,
    pub messages: bool,
    pub mentions: bool,
}

impl Default for SoundSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            volume: 60.0,
            voice_room: true,
            messages: true,
            mentions: true,
        }
    }
}

impl SoundSettings {
    /// Linear gain for the volume slider (perceptual curve, 0 is silent).
    pub fn gain(&self) -> f32 {
        let v = (self.volume / 100.0).clamp(0.0, 1.0);
        v * v
    }
}

/// Decides whether `event` should be heard right now. `deafened` is the local deafen state.
///
/// While deafened nothing plays except the sound announcing that you can hear again.
pub fn select(event: SoundEvent, settings: &SoundSettings, deafened: bool) -> Option<SoundEvent> {
    if !settings.enabled || settings.gain() <= 0.0 {
        return None;
    }
    if deafened && event != SoundEvent::Undeafened {
        return None;
    }
    let allowed = match event.category() {
        SoundCategory::VoiceRoom => settings.voice_room,
        SoundCategory::Messages => settings.messages,
        SoundCategory::Mentions => settings.mentions,
        SoundCategory::System => true,
    };
    allowed.then_some(event)
}

/// Picks the sound for an incoming message, or `None` for silence.
///
/// Your own messages are silent; a mention is announced even in the channel you are viewing
/// (it is addressed to you), an ordinary message only when you are looking elsewhere.
pub fn message_event(own: bool, mentions_me: bool, viewing_this_chat: bool) -> Option<SoundEvent> {
    if own {
        None
    } else if mentions_me {
        Some(SoundEvent::Mention)
    } else if viewing_this_chat {
        None
    } else {
        Some(SoundEvent::Message)
    }
}

/// True when `content` addresses this user: `@nickname` (case-insensitive, whole word),
/// `@everyone` or `@here`.
pub fn is_mention(content: &str, nickname: &str) -> bool {
    let lowered = content.to_lowercase();
    let nick = nickname.trim().to_lowercase();
    lowered.match_indices('@').any(|(at, _)| {
        let word: String = lowered[at + 1..]
            .chars()
            .take_while(|c| c.is_alphanumeric() || matches!(c, '_' | '-' | '.'))
            .collect();
        let word = word.trim_end_matches('.');
        !word.is_empty()
            && (word == "everyone" || word == "here" || (!nick.is_empty() && word == nick))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn master_switch_and_zero_volume_silence_everything() {
        let off = SoundSettings {
            enabled: false,
            ..Default::default()
        };
        assert_eq!(select(SoundEvent::Error, &off, false), None);
        let quiet = SoundSettings {
            volume: 0.0,
            ..Default::default()
        };
        assert_eq!(select(SoundEvent::Message, &quiet, false), None);
    }

    #[test]
    fn categories_are_switched_independently() {
        let settings = SoundSettings {
            voice_room: false,
            messages: true,
            mentions: false,
            ..Default::default()
        };
        assert_eq!(select(SoundEvent::PeerJoined, &settings, false), None);
        assert_eq!(select(SoundEvent::MicMuted, &settings, false), None);
        assert_eq!(select(SoundEvent::Mention, &settings, false), None);
        assert_eq!(
            select(SoundEvent::Message, &settings, false),
            Some(SoundEvent::Message)
        );
        // Connection and error sounds only depend on the master switch.
        assert_eq!(
            select(SoundEvent::ConnectionLost, &settings, false),
            Some(SoundEvent::ConnectionLost)
        );
    }

    #[test]
    fn deafen_silences_everything_except_the_undeafen_sound() {
        let settings = SoundSettings::default();
        for event in [
            SoundEvent::Message,
            SoundEvent::Mention,
            SoundEvent::PeerJoined,
            SoundEvent::Deafened,
            SoundEvent::Error,
            SoundEvent::ConnectionLost,
        ] {
            assert_eq!(select(event, &settings, true), None, "{event:?}");
        }
        assert_eq!(
            select(SoundEvent::Undeafened, &settings, true),
            Some(SoundEvent::Undeafened)
        );
        assert_eq!(
            select(SoundEvent::Undeafened, &settings, false),
            Some(SoundEvent::Undeafened)
        );
    }

    #[test]
    fn message_sound_follows_focus_ownership_and_mentions() {
        assert_eq!(message_event(true, true, false), None);
        assert_eq!(message_event(false, false, true), None);
        assert_eq!(
            message_event(false, false, false),
            Some(SoundEvent::Message)
        );
        assert_eq!(message_event(false, true, true), Some(SoundEvent::Mention));
        assert_eq!(message_event(false, true, false), Some(SoundEvent::Mention));
    }

    #[test]
    fn mentions_match_whole_words_only() {
        assert!(is_mention("hey @Alice, look", "alice"));
        assert!(is_mention("@alice", "Alice"));
        assert!(is_mention("ping @everyone", "bob"));
        assert!(is_mention("@here meeting", "bob"));
        assert!(is_mention("thanks @alice.", "alice"));
        assert!(!is_mention("hey @alicia", "alice"));
        assert!(!is_mention("mail alice@example.com", "example"));
        assert!(!is_mention("alice without at", "alice"));
        assert!(!is_mention("@", ""));
    }

    #[test]
    fn settings_deserialize_with_defaults_and_clamp_volume_gain() {
        let parsed: SoundSettings = serde_json::from_str(r#"{"volume":100.0}"#).unwrap();
        assert!(parsed.enabled && parsed.voice_room && parsed.messages && parsed.mentions);
        assert!((parsed.gain() - 1.0).abs() < f32::EPSILON);
        let loud = SoundSettings {
            volume: 900.0,
            ..Default::default()
        };
        assert!((loud.gain() - 1.0).abs() < f32::EPSILON);
    }
}
