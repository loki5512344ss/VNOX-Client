use super::{
    ConnState, NetCommand, NetEvent, UiState, begin_olm_scope, cache_olm_drafts, olm_send_command,
    process_olm_event, reset_olm_connection,
};
use crate::ui::state::DmConversation;

const ACCOUNT: &str = "22222222-2222-4222-8222-222222222222";
const OWN: &str = "11111111-1111-4111-8111-111111111111";

#[path = "olm_wave2.rs"]
mod wave2;

fn ready_ui() -> UiState {
    let mut ui = UiState {
        olm_scope: Some(("one.example:7600".into(), "aa".repeat(32))),
        conn: ConnState::Connected {
            session_id: "current".into(),
            node_name: "fixture".into(),
        },
        olm_ready: Some(("current".into(), OWN.into())),
        ..Default::default()
    };
    ui.dm_conversations.push(DmConversation {
        dm_id: format!("olm:{ACCOUNT}"),
        other_account_id: ACCOUNT.into(),
        other_nickname: "peer".into(),
        unread_count: 0,
        e2ee_enabled: true,
        pending_message: None,
    });
    ui.active_dm_id = Some(format!("olm:{ACCOUNT}"));
    ui.remember_draft("secret draft".into());
    ui
}

#[test]
fn late_connected_cannot_attach_old_session_to_new_gateway_drafts() {
    let mut ui = ready_ui();
    begin_olm_scope(&mut ui, "two.example:7600".into(), "aa".repeat(32));
    ui.connection = serde_json::from_value(serde_json::json!({
        "last_server":"two.example:7600"
    }))
    .unwrap();
    let before = ui.olm_saved_drafts.clone();
    let gateway = "one.example:7600";
    if crate::ui::dialogs::connect::accepts_connected(&ui, gateway, true) {
        reset_olm_connection(&mut ui, true);
        ui.conn = ConnState::Connected {
            session_id: "late-old".into(),
            node_name: "old".into(),
        };
    }
    process_olm_event(
        &mut ui,
        &NetEvent::OlmReady {
            session_id: "late-old".into(),
            account_id: OWN.into(),
        },
    );
    assert!(ui.olm_ready.is_none());
    assert!(ui.dm_conversations.is_empty());
    assert!(ui.chat_input.is_empty());
    assert_eq!(ui.olm_saved_drafts, before);
    assert!(crate::ui::dialogs::connect::accepts_connected(
        &ui,
        "two.example:7600",
        true
    ));
}

#[test]
fn stopped_send_unavailability_revokes_readiness_and_preserves_rejected_draft() {
    let mut ui = ready_ui();
    let id = "33333333-3333-4333-8333-333333333333";
    ui.dm_conversations[0].pending_message = Some((id.into(), "secret draft".into()));
    cache_olm_drafts(&mut ui);
    for event in [
        NetEvent::OlmSendRejected {
            session_id: "current".into(),
            message_id: id.into(),
        },
        NetEvent::OlmUnavailable {
            session_id: "current".into(),
        },
    ] {
        process_olm_event(&mut ui, &event);
    }
    assert!(ui.olm_ready.is_none());
    assert!(!ui.dm_conversations[0].e2ee_enabled);
    assert!(ui.dm_conversations[0].pending_message.is_none());
    assert_eq!(ui.chat_input, "secret draft");
    assert_eq!(
        ui.olm_saved_drafts.values().next().map(String::as_str),
        Some("secret draft")
    );
}

#[test]
fn olm_send_is_account_addressed_and_fenced_to_current_session() {
    let ui = ready_ui();
    let command =
        olm_send_command(&ui, "33333333-3333-4333-8333-333333333333", "secret draft").unwrap();
    let NetCommand::ForSession {
        session_id,
        command,
    } = command
    else {
        panic!("must fence Olm send")
    };
    assert_eq!(session_id, "current");
    let NetCommand::OlmSend {
        recipient_account_id,
        content,
        ..
    } = *command
    else {
        panic!("must send Olm")
    };
    assert_eq!(recipient_account_id, ACCOUNT);
    assert_eq!(content, "secret draft");
    assert_eq!(ui.chat_input, "secret draft");
}

#[test]
fn unsupported_or_stale_olm_keeps_dm_draft() {
    let mut ui = ready_ui();
    for ready in [None, Some(("previous-node".into(), OWN.into()))] {
        ui.olm_ready = ready;
        assert!(
            olm_send_command(&ui, "33333333-3333-4333-8333-333333333333", "secret draft").is_err()
        );
        assert_eq!(ui.chat_input, "secret draft");
    }
}

#[test]
fn malformed_or_auth_key_target_cannot_be_an_olm_account() {
    let mut ui = ready_ui();
    for invalid in [
        "",
        "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
        "22222222222242228222222222222222",
    ] {
        ui.dm_conversations[0].other_account_id = invalid.into();
        assert!(
            olm_send_command(&ui, "33333333-3333-4333-8333-333333333333", "secret draft").is_err()
        );
    }
}

#[test]
fn previous_node_olm_history_and_ready_events_are_ignored() {
    let mut ui = ready_ui();
    process_olm_event(
        &mut ui,
        &NetEvent::OlmReady {
            session_id: "previous-node".into(),
            account_id: ACCOUNT.into(),
        },
    );
    assert_eq!(ui.olm_ready, Some(("current".into(), OWN.into())));
    process_olm_event(
        &mut ui,
        &NetEvent::OlmMessage {
            session_id: "previous-node".into(),
            message: vnox_client::crypto::store::OlmMessage {
                message_id: "33333333-3333-4333-8333-333333333333".into(),
                sender_account_id: ACCOUNT.into(),
                recipient_account_id: OWN.into(),
                sender_device_id: "aa".repeat(32),
                recipient_device_id: "bb".repeat(32),
                content: "old node secret".into(),
                timestamp: 1,
            },
        },
    );
    assert!(ui.dm_messages.is_empty());
}

#[test]
fn only_persisted_current_message_acceptance_clears_unchanged_draft() {
    let mut ui = ready_ui();
    let id = "33333333-3333-4333-8333-333333333333";
    ui.dm_conversations[0].pending_message = Some((id.into(), "secret draft".into()));
    cache_olm_drafts(&mut ui);
    let event = NetEvent::OlmMessage {
        session_id: "current".into(),
        message: vnox_client::crypto::store::OlmMessage {
            message_id: id.into(),
            sender_account_id: OWN.into(),
            recipient_account_id: ACCOUNT.into(),
            sender_device_id: "aa".repeat(32),
            recipient_device_id: "bb".repeat(32),
            content: "secret draft".into(),
            timestamp: 1,
        },
    };
    if let NetEvent::OlmMessage { message, .. } = &event {
        process_olm_event(
            &mut ui,
            &NetEvent::OlmMessage {
                session_id: "old-node".into(),
                message: message.clone(),
            },
        );
    }
    assert_eq!(ui.chat_input, "secret draft");
    assert_eq!(ui.olm_saved_drafts.len(), 1);
    process_olm_event(&mut ui, &event);
    assert!(ui.chat_input.is_empty());
    assert!(ui.olm_saved_drafts.is_empty());
    process_olm_event(&mut ui, &event);
    assert_eq!(ui.dm_messages[&format!("olm:{ACCOUNT}")].len(), 1);
}

#[test]
fn new_draft_is_preserved_when_earlier_send_is_persisted() {
    let mut ui = ready_ui();
    ui.dm_conversations[0].pending_message = Some((
        "33333333-3333-4333-8333-333333333333".into(),
        "older".into(),
    ));
    let event = NetEvent::OlmMessage {
        session_id: "current".into(),
        message: vnox_client::crypto::store::OlmMessage {
            message_id: "33333333-3333-4333-8333-333333333333".into(),
            sender_account_id: OWN.into(),
            recipient_account_id: ACCOUNT.into(),
            sender_device_id: "aa".repeat(32),
            recipient_device_id: "bb".repeat(32),
            content: "older".into(),
            timestamp: 1,
        },
    };
    process_olm_event(&mut ui, &event);
    assert_eq!(ui.chat_input, "secret draft");
}

#[test]
fn readiness_arriving_after_thread_open_updates_existing_conversations() {
    let mut ui = ready_ui();
    ui.olm_ready = None;
    ui.dm_conversations[0].e2ee_enabled = false;
    process_olm_event(
        &mut ui,
        &NetEvent::OlmReady {
            session_id: "current".into(),
            account_id: OWN.into(),
        },
    );
    assert!(ui.dm_conversations[0].e2ee_enabled);
    process_olm_event(
        &mut ui,
        &NetEvent::OlmUnavailable {
            session_id: "current".into(),
        },
    );
    assert!(ui.olm_ready.is_none());
    assert!(!ui.dm_conversations[0].e2ee_enabled);
    assert_eq!(ui.chat_input, "secret draft");
}

#[test]
fn durable_history_restores_account_thread_before_dm_start_without_selecting_it() {
    let mut ui = ready_ui();
    ui.dm_conversations.clear();
    ui.active_dm_id = None;
    process_olm_event(
        &mut ui,
        &NetEvent::OlmMessage {
            session_id: "current".into(),
            message: vnox_client::crypto::store::OlmMessage {
                message_id: "33333333-3333-4333-8333-333333333333".into(),
                sender_account_id: ACCOUNT.into(),
                recipient_account_id: OWN.into(),
                sender_device_id: "aa".repeat(32),
                recipient_device_id: "bb".repeat(32),
                content: "restored".into(),
                timestamp: 1,
            },
        },
    );
    assert_eq!(ui.dm_conversations[0].other_account_id, ACCOUNT);
    assert_eq!(
        ui.dm_messages[&format!("olm:{ACCOUNT}")][0].content,
        "restored"
    );
    assert!(ui.active_dm_id.is_none());
}

#[test]
fn switching_nodes_clears_previous_account_history_and_pending_draft_callbacks() {
    let mut ui = ready_ui();
    ui.dm_messages.insert(format!("olm:{ACCOUNT}"), Vec::new());
    cache_olm_drafts(&mut ui);
    reset_olm_connection(&mut ui, false);
    assert!(ui.olm_ready.is_none());
    assert!(ui.dm_conversations.is_empty());
    assert!(ui.dm_messages.is_empty());
    assert!(ui.active_dm_id.is_none());
    assert!(ui.drafts.keys().all(|key| !key.starts_with("dm:")));
    assert_eq!(
        ui.olm_saved_drafts.values().next().map(String::as_str),
        Some("secret draft")
    );
}

#[test]
fn claim_pending_draft_survives_disconnect_failure_and_explicit_same_gateway_reconnect() {
    for terminal in [false, true] {
        let mut ui = ready_ui();
        ui.dm_conversations[0].pending_message = Some((
            "33333333-3333-4333-8333-333333333333".into(),
            "secret draft".into(),
        ));
        cache_olm_drafts(&mut ui);
        if terminal {
            ui.clear_server_conversations();
        }
        begin_olm_scope(&mut ui, "one.example:7600".into(), "aa".repeat(32));
        ui.conn = ConnState::Connected {
            session_id: "reconnected".into(),
            node_name: "fixture".into(),
        };
        process_olm_event(
            &mut ui,
            &NetEvent::OlmReady {
                session_id: "reconnected".into(),
                account_id: OWN.into(),
            },
        );
        assert_eq!(ui.chat_input, "secret draft");
        assert_eq!(ui.active_dm_id, Some(format!("olm:{ACCOUNT}")));
        assert!(ui.dm_conversations[0].pending_message.is_none());
    }
}

#[test]
fn scoped_unsent_text_is_hidden_on_other_gateway_or_auth_and_restored_on_return() {
    let mut ui = ready_ui();
    begin_olm_scope(&mut ui, "two.example:7600".into(), "aa".repeat(32));
    ui.conn = ConnState::Connected {
        session_id: "other".into(),
        node_name: "other".into(),
    };
    process_olm_event(
        &mut ui,
        &NetEvent::OlmReady {
            session_id: "other".into(),
            account_id: OWN.into(),
        },
    );
    assert!(ui.chat_input.is_empty());
    assert!(ui.dm_conversations.is_empty());
    begin_olm_scope(&mut ui, "one.example:7600".into(), "bb".repeat(32));
    ui.conn = ConnState::Connected {
        session_id: "other-auth".into(),
        node_name: "other".into(),
    };
    process_olm_event(
        &mut ui,
        &NetEvent::OlmReady {
            session_id: "other-auth".into(),
            account_id: OWN.into(),
        },
    );
    assert!(ui.chat_input.is_empty());
    assert!(ui.dm_conversations.is_empty());
    begin_olm_scope(&mut ui, "one.example:7600".into(), "aa".repeat(32));
    ui.conn = ConnState::Connected {
        session_id: "returned".into(),
        node_name: "fixture".into(),
    };
    process_olm_event(
        &mut ui,
        &NetEvent::OlmReady {
            session_id: "returned".into(),
            account_id: OWN.into(),
        },
    );
    assert_eq!(ui.chat_input, "secret draft");
}

#[test]
fn claim_backoff_warning_does_not_allow_a_second_send_of_the_same_draft() {
    let mut ui = ready_ui();
    let id = "33333333-3333-4333-8333-333333333333";
    ui.dm_conversations[0].pending_message = Some((id.into(), "secret draft".into()));
    process_olm_event(
        &mut ui,
        &NetEvent::OlmWarning {
            session_id: "current".into(),
            message: "claim timed out; retrying".into(),
        },
    );
    assert!(ui.dm_conversations[0].pending_message.is_some());
    assert_eq!(ui.chat_input, "secret draft");
    process_olm_event(
        &mut ui,
        &NetEvent::OlmSendRejected {
            session_id: "old-node".into(),
            message_id: id.into(),
        },
    );
    assert!(ui.dm_conversations[0].pending_message.is_some());
    process_olm_event(
        &mut ui,
        &NetEvent::OlmSendRejected {
            session_id: "current".into(),
            message_id: id.into(),
        },
    );
    assert!(ui.dm_conversations[0].pending_message.is_none());
    assert_eq!(ui.chat_input, "secret draft");
}
