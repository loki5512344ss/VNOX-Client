
use super::{SoundEvent, SoundSettings, is_mention, message_event, select};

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
