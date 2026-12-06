use crate::ui::nav::events::channel_state_confirms_join;

use super::{NetEvent, UiState, process_net_event};

fn voice_ack(channel: &str) -> NetEvent {
    NetEvent::ChannelState {
        channel_id: channel.into(),
        channel_name: "Voice room".into(),
        kind: "voice".into(),
        members: vec![],
        voice_endpoint: "127.0.0.1:7601".into(),
        guild_id: None,
        parent_id: None,
        position: 0,
    }
}

#[tokio::test]
async fn profile_outage_warning_preserves_pending_voice_until_valid_ack_but_server_denial_cancels()
{
    let identity = crate::crypto::identity::generate("profile-warning-fixture");
    let trust = crate::net::trust::TrustStore::load(std::env::temp_dir().join(format!(
        "vnox-profile-warning-{}.json",
        uuid::Uuid::new_v4()
    )));
    let net = crate::net::spawn_with_trust(identity, trust);
    let mut ui = UiState::default();
    assert!(ui.request_voice_join("voice"));
    process_net_event(
        &mut ui,
        &net,
        NetEvent::ProfileWarning {
            message: "Central profile refresh failed; using last verified profile".into(),
            rejected_join: None,
        },
    );
    assert_eq!(ui.pending_voice_join.as_deref(), Some("voice"));
    assert!(channel_state_confirms_join(&ui, "voice", "voice", false));
    process_net_event(&mut ui, &net, voice_ack("voice"));
    assert_eq!(ui.voice_target.as_deref(), Some("voice"));
    assert!(ui.pending_voice_join.is_none());

    ui.voice_target = None;
    assert!(ui.request_voice_join("denied-room"));
    process_net_event(
        &mut ui,
        &net,
        NetEvent::Error {
            code: 1,
            message: "VOICE_SPEAK permission required".into(),
        },
    );
    assert!(ui.pending_voice_join.is_none());
    assert!(!channel_state_confirms_join(
        &ui,
        "denied-room",
        "voice",
        false
    ));
    process_net_event(&mut ui, &net, voice_ack("denied-room"));
    assert!(ui.voice_target.is_none());
}

#[tokio::test]
async fn full_profile_queue_warning_cancels_only_the_explicitly_rejected_join() {
    let identity = crate::crypto::identity::generate("profile-queue-fixture");
    let trust = crate::net::trust::TrustStore::load(
        std::env::temp_dir().join(format!("vnox-profile-queue-{}.json", uuid::Uuid::new_v4())),
    );
    let net = crate::net::spawn_with_trust(identity, trust);
    let mut ui = UiState::default();
    assert!(ui.request_voice_join("accepted-room"));
    for rejected_join in [None, Some("another-room".into())] {
        process_net_event(
            &mut ui,
            &net,
            NetEvent::ProfileWarning {
                message: "Too many pending profile actions; retry shortly".into(),
                rejected_join,
            },
        );
        assert_eq!(ui.pending_voice_join.as_deref(), Some("accepted-room"));
    }
    process_net_event(
        &mut ui,
        &net,
        NetEvent::ProfileWarning {
            message: "Too many pending profile actions; retry shortly".into(),
            rejected_join: Some("accepted-room".into()),
        },
    );
    assert!(ui.pending_voice_join.is_none());
}
