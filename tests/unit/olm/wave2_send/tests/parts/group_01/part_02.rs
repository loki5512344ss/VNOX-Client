#[test]
fn wave2_stale_session_or_recipient_cannot_change_delivery_state() {
    let mut ui = ready_ui();
    queue_olm_send(&mut ui, FIRST, "current payload").unwrap();
    for (session, recipient) in [("old-session", ACCOUNT), ("current", OWN)] {
        for state in [
            OlmDeliveryState::Queued,
            OlmDeliveryState::Retrying,
            OlmDeliveryState::Sent,
        ] {
            process_olm_event(
                &mut ui,
                &NetEvent::OlmSendState {
                    session_id: session.into(),
                    recipient_account_id: recipient.into(),
                    message_id: FIRST.into(),
                    state,
                },
            );
            assert!(matches!(ui.olm_outbox[FIRST].state, DmDelivery::Sending));
        }
        process_olm_event(
            &mut ui,
            &NetEvent::OlmSendFailed {
                session_id: session.into(),
                recipient_account_id: recipient.into(),
                message_id: FIRST.into(),
                reason: OlmSendFailure::NoDevices,
            },
        );
        assert!(matches!(ui.olm_outbox[FIRST].state, DmDelivery::Sending));
    }
    assert_eq!(ui.dm_messages[&format!("olm:{ACCOUNT}")].len(), 1);
    assert_eq!(ui.olm_outbox[FIRST].content, "current payload");
    process_olm_event(
        &mut ui,
        &NetEvent::OlmSendState {
            session_id: "current".into(),
            recipient_account_id: ACCOUNT.into(),
            message_id: FIRST.into(),
            state: OlmDeliveryState::Sent,
        },
    );
    assert!(matches!(ui.olm_outbox[FIRST].state, DmDelivery::Sent));
    for (session, recipient) in [("old-session", ACCOUNT), ("current", OWN)] {
        process_olm_event(
            &mut ui,
            &NetEvent::OlmSendState {
                session_id: session.into(),
                recipient_account_id: recipient.into(),
                message_id: FIRST.into(),
                state: OlmDeliveryState::Retrying,
            },
        );
        assert!(matches!(ui.olm_outbox[FIRST].state, DmDelivery::Sent));
    }
}

#[test]
fn wave2_rejection_leaves_a_visible_message_with_nonempty_failure_reason() {
    let mut ui = ready_ui();
    queue_olm_send(&mut ui, FIRST, "keep failed payload").unwrap();
    process_olm_event(
        &mut ui,
        &NetEvent::OlmSendRejected {
            session_id: "current".into(),
            message_id: FIRST.into(),
        },
    );
    assert_eq!(
        ui.dm_messages[&format!("olm:{ACCOUNT}")][0].content,
        "keep failed payload"
    );
    assert!(
        matches!(&ui.olm_outbox[FIRST].state, DmDelivery::Failed(reason) if !reason.trim().is_empty())
    );
    assert_eq!(ui.olm_outbox[FIRST].content, "keep failed payload");
}

#[test]
fn wave2_retry_reuses_message_id_without_adding_a_second_row() {
    let mut ui = ready_ui();
    queue_olm_send(&mut ui, FIRST, "retry me").unwrap();
    process_olm_event(
        &mut ui,
        &NetEvent::OlmSendRejected {
            session_id: "current".into(),
            message_id: FIRST.into(),
        },
    );
    let command = queue_olm_send(&mut ui, FIRST, "retry me").unwrap();
    let NetCommand::ForSession { command, .. } = command else {
        panic!("session fence");
    };
    assert!(matches!(*command, NetCommand::OlmSend { message_id, .. } if message_id == FIRST));
    assert_eq!(ui.dm_messages[&format!("olm:{ACCOUNT}")].len(), 1);
    assert!(matches!(ui.olm_outbox[FIRST].state, DmDelivery::Sending));
}

#[test]
fn wave2_stale_rejection_cannot_fail_a_current_send() {
    let mut ui = ready_ui();
    queue_olm_send(&mut ui, FIRST, "current payload").unwrap();
    process_olm_event(
        &mut ui,
        &NetEvent::OlmSendRejected {
            session_id: "old-session".into(),
            message_id: FIRST.into(),
        },
    );
    assert!(matches!(ui.olm_outbox[FIRST].state, DmDelivery::Sending));
}

#[test]
fn wave2_two_pending_payloads_survive_same_scope_reconnect_with_empty_composer() {
    let mut ui = ready_ui();
    queue_olm_send(&mut ui, FIRST, "first payload").unwrap();
    queue_olm_send(&mut ui, SECOND, "second payload").unwrap();
    assert!(ui.chat_input.is_empty());
    begin_olm_scope(&mut ui, "one.example:7600".into(), "aa".repeat(32));
    assert_eq!(ui.dm_messages[&format!("olm:{ACCOUNT}")].len(), 2);
    assert_eq!(ui.olm_outbox[FIRST].content, "first payload");
    assert_eq!(ui.olm_outbox[SECOND].content, "second payload");
    begin_olm_scope(&mut ui, "two.example:7600".into(), "aa".repeat(32));
    assert!(
        ui.dm_messages.is_empty(),
        "other node must not see private history"
    );
    assert!(
        ui.olm_outbox.is_empty(),
        "other node must not send private pending payloads"
    );
}
