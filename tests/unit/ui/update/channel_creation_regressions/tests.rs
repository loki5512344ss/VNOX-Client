use super::{NetEvent, UiState, chat_handle};
use crate::ui::nav::events::channel_state_confirms_join;
use crate::ui::state::VoiceUiState;

fn state_event(id: &str, kind: &str) -> NetEvent {
    NetEvent::ChannelState {
        channel_id: id.into(),
        channel_name: "Created".into(),
        kind: kind.into(),
        members: vec![],
        voice_endpoint: "127.0.0.1:7601".into(),
        guild_id: None,
        parent_id: None,
        position: 0,
    }
}
#[tokio::test]
async fn create_and_late_cancelled_create_never_join_select_or_request_receipts() {
    let identity = crate::crypto::identity::generate("fixture");
    let trust = crate::net::trust::TrustStore::load(
        std::env::temp_dir().join(format!("vnox-admin-fixture-{}.json", uuid::Uuid::new_v4())),
    );
    let net = crate::net::spawn_with_trust(identity, trust);
    let mut ui = UiState {
        voice_target: Some("existing-room".into()),
        voice: VoiceUiState::Active {
            channel: "existing-room".into(),
        },
        ..Default::default()
    };
    assert!(!channel_state_confirms_join(
        &ui, "new-room", "voice", false
    ));
    chat_handle(&mut ui, &net, state_event("new-room", "voice"));
    assert_eq!(ui.voice_target.as_deref(), Some("existing-room"));
    assert_eq!(
        ui.voice,
        VoiceUiState::Active {
            channel: "existing-room".into()
        }
    );
    assert!(ui.pending_voice_join.is_none());
    assert!(ui.active_channel.is_none());
    assert!(!channel_state_confirms_join(&ui, "new-text", "text", false));
    chat_handle(&mut ui, &net, state_event("new-text", "text"));
    assert!(ui.active_channel.is_none());
    // A cancelled create has no active dialog/pending join when its late ACK arrives.
    ui.voice_target = None;
    ui.voice = VoiceUiState::Off;
    chat_handle(&mut ui, &net, state_event("late-room", "voice"));
    assert!(ui.voice_target.is_none());
    assert_eq!(ui.voice, VoiceUiState::Off);
    // An explicit click on Join remains sufficient, including an empty fixture snapshot.
    assert!(ui.request_voice_join("new-room"));
    assert!(channel_state_confirms_join(&ui, "new-room", "voice", false));
    chat_handle(&mut ui, &net, state_event("new-room", "voice"));
    assert_eq!(ui.voice_target.as_deref(), Some("new-room"));
    assert!(ui.pending_voice_join.is_none());
}
