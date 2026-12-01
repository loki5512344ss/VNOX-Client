
use super::{AudioPreferences, resolve_mode};

fn parse(text: &str) -> AudioPreferences {
    serde_json::from_str(text).unwrap()
}

#[test]
fn fresh_profile_uses_voice_activation() {
    assert_eq!(resolve_mode(&parse("{}")), (1, false));
}

#[test]
fn legacy_push_to_talk_is_kept_not_silently_opened() {
    assert_eq!(
        resolve_mode(&parse(r#"{"mode":0,"volume":50.0}"#)),
        (0, true)
    );
}

#[test]
fn explicit_push_to_talk_is_kept() {
    assert_eq!(
        resolve_mode(&parse(r#"{"mode":0,"mode_chosen":true}"#)),
        (0, true)
    );
}

#[test]
fn stored_modes_are_kept_and_clamped() {
    assert_eq!(resolve_mode(&parse(r#"{"mode":1}"#)), (1, true));
    assert_eq!(resolve_mode(&parse(r#"{"mode":2}"#)), (2, true));
    assert_eq!(resolve_mode(&parse(r#"{"mode":9}"#)), (2, true));
}
