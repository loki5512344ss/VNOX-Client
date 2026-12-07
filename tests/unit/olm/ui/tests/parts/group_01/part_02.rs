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
