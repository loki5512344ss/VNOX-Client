
use super::{ConnState, NetEvent, SoundEvent, UiState, VoiceUiState, sound_for_event};

fn connected_ui() -> UiState {
    UiState {
        conn: ConnState::Connected {
            session_id: "s".into(),
            node_name: "n".into(),
        },
        active_channel: Some("general".into()),
        ..UiState::default()
    }
}

fn chat(channel: &str, sender: &str, content: &str) -> NetEvent {
    NetEvent::ChatMessage {
        message_id: "m".into(),
        channel_id: channel.into(),
        sender_id: sender.into(),
        nickname: sender.into(),
        content: content.into(),
        timestamp: 0,
        reply_to: None,
    }
}

#[test]
fn messages_sound_only_outside_the_viewed_channel() {
    let ui = connected_ui();
    assert_eq!(
        sound_for_event(&ui, "me", "me", &chat("general", "bob", "hi")),
        None
    );
    assert_eq!(
        sound_for_event(&ui, "me", "me", &chat("random", "bob", "hi")),
        Some(SoundEvent::Message)
    );
    assert_eq!(
        sound_for_event(&ui, "me", "me", &chat("random", "me", "hi")),
        None
    );
}

#[test]
fn viewing_the_voice_page_does_not_count_as_viewing_the_channel() {
    let ui = UiState {
        showing_voice: true,
        ..connected_ui()
    };
    assert_eq!(
        sound_for_event(&ui, "me", "me", &chat("general", "bob", "hi")),
        Some(SoundEvent::Message)
    );
}

#[test]
fn mentions_use_the_mention_sound_even_in_the_viewed_channel() {
    let ui = connected_ui();
    assert_eq!(
        sound_for_event(&ui, "me", "Alice", &chat("general", "bob", "hey @alice")),
        Some(SoundEvent::Mention)
    );
}

#[test]
fn peers_are_announced_only_in_the_voice_room_you_are_in() {
    let ui = UiState {
        voice: VoiceUiState::Active {
            channel: "lounge".into(),
        },
        ..connected_ui()
    };
    let join = |channel: &str, user: &str| NetEvent::UserJoin {
        account_id: String::new(),
        avatar_url: String::new(),
        channel_id: channel.into(),
        user_id: user.into(),
        nickname: user.into(),
    };
    assert_eq!(
        sound_for_event(&ui, "me", "me", &join("lounge", "bob")),
        Some(SoundEvent::PeerJoined)
    );
    assert_eq!(
        sound_for_event(&ui, "me", "me", &join("lounge", "me")),
        None
    );
    assert_eq!(
        sound_for_event(&ui, "me", "me", &join("general", "bob")),
        None
    );
    let leave = NetEvent::UserLeave {
        channel_id: "lounge".into(),
        user_id: "bob".into(),
    };
    assert_eq!(
        sound_for_event(&ui, "me", "me", &leave),
        Some(SoundEvent::PeerLeft)
    );
}

#[test]
fn only_an_established_connection_can_be_lost() {
    let lost = NetEvent::Disconnected {
        reason: "x".into(),
        will_retry: true,
    };
    assert_eq!(
        sound_for_event(&connected_ui(), "me", "me", &lost),
        Some(SoundEvent::ConnectionLost)
    );
    assert_eq!(
        sound_for_event(&UiState::default(), "me", "me", &lost),
        None
    );
}
