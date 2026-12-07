use super::{ACCOUNT, FIRST, OWN, SECOND, ready_ui};
use crate::ui::home::olm::{begin_olm_scope, process_olm_event, queue_olm_send};
use crate::ui::state::dm::DmDelivery;
use vnox_client::proto::types::{NetCommand, NetEvent, OlmDeliveryState, OlmSendFailure};

#[test]
fn wave2_terminal_storage_failures_leave_both_originals_failed_and_retryable() {
    let mut ui = ready_ui();
    queue_olm_send(&mut ui, FIRST, "active original").unwrap();
    queue_olm_send(&mut ui, SECOND, "queued original").unwrap();
    let originals: Vec<_> = [FIRST, SECOND]
        .iter()
        .map(|id| {
            let send = &ui.olm_outbox[*id];
            (
                send.content.clone(),
                send.timestamp,
                send.conversation_id.clone(),
            )
        })
        .collect();
    // Matches the terminal action-to-event mapping exercised by the transport
    // commit-failure regressions: each affected logical message, then Unavailable.
    for id in [FIRST, SECOND] {
        process_olm_event(
            &mut ui,
            &NetEvent::OlmSendFailed {
                session_id: "current".into(),
                recipient_account_id: ACCOUNT.into(),
                message_id: id.into(),
                reason: OlmSendFailure::StorageUnavailable,
            },
        );
    }
    process_olm_event(
        &mut ui,
        &NetEvent::OlmUnavailable {
            session_id: "current".into(),
        },
    );
    for (index, id) in [FIRST, SECOND].iter().enumerate() {
        let send = &ui.olm_outbox[*id];
        assert!(matches!(&send.state, DmDelivery::Failed(reason) if !reason.is_empty()));
        assert_eq!(
            (
                send.content.clone(),
                send.timestamp,
                send.conversation_id.clone()
            ),
            originals[index]
        );
    }
    assert_eq!(ui.dm_messages[&format!("olm:{ACCOUNT}")].len(), 2);
    assert!(ui.olm_ready.is_none());
}

#[test]
fn wave2_discard_legacy_rejection_refuses_uncertain_cancellation_and_preserves_composer() {
    let mut ui = ready_ui();
    queue_olm_send(&mut ui, FIRST, "failed payload").unwrap();
    queue_olm_send(&mut ui, SECOND, "still sending").unwrap();
    process_olm_event(
        &mut ui,
        &NetEvent::OlmSendRejected {
            session_id: "current".into(),
            message_id: FIRST.into(),
        },
    );
    ui.remember_draft("unrelated new draft".into());
    let drafts = ui.drafts.clone();
    let conversation = ui.active_dm_id.clone();
    assert_retained_discard_error(crate::ui::home::send::discard_failed(&mut ui, FIRST));
    assert_eq!(ui.olm_outbox[FIRST].content, "failed payload");
    assert!(matches!(ui.olm_outbox[FIRST].state, DmDelivery::Failed(_)));
    let rows = &ui.dm_messages[&format!("olm:{ACCOUNT}")];
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].message_id, FIRST);
    assert_eq!(rows[1].message_id, SECOND);
    assert_eq!(ui.olm_outbox[SECOND].content, "still sending");
    assert!(matches!(ui.olm_outbox[SECOND].state, DmDelivery::Sending));
    assert_eq!(ui.chat_input, "unrelated new draft");
    assert_eq!(ui.drafts, drafts);
    assert_eq!(ui.active_dm_id, conversation);
}

fn assert_retained_discard_error(result: Result<(), &'static str>) {
    let error =
        result.expect_err("a failed UI row cannot cancel a possibly durable encrypted send");
    let error = error.to_ascii_lowercase();
    for detail in ["encrypted", "retry", "retain", "cannot cancel"] {
        assert!(
            error.contains(detail),
            "explain {detail:?} in discard refusal: {error}"
        );
    }
}

fn fail_send(ui: &mut crate::ui::state::UiState, reason: OlmSendFailure) {
    process_olm_event(
        ui,
        &NetEvent::OlmSendFailed {
            session_id: "current".into(),
            recipient_account_id: ACCOUNT.into(),
            message_id: FIRST.into(),
            reason,
        },
    );
}

#[test]
fn wave2_discard_refuses_ambiguous_failure_producers_without_mutation() {
    for reason in [
        OlmSendFailure::Timeout,
        OlmSendFailure::GatewayRejected,
        OlmSendFailure::SessionChanged,
        OlmSendFailure::IdentityChanged,
        OlmSendFailure::StorageUnavailable,
    ] {
        let mut ui = ready_ui();
        queue_olm_send(&mut ui, FIRST, "retained original").unwrap();
        process_olm_event(&mut ui, &prepared(FIRST, "retained original"));
        fail_send(&mut ui, reason);
        ui.remember_draft("unrelated draft".into());
        let before = format!("{:?}", ui.olm_outbox);
        let history = format!("{:?}", ui.dm_messages);
        let drafts = ui.drafts.clone();
        assert_retained_discard_error(crate::ui::home::send::discard_failed(&mut ui, FIRST));
        assert_eq!(format!("{:?}", ui.olm_outbox), before, "{reason:?}");
        assert_eq!(format!("{:?}", ui.dm_messages), history, "{reason:?}");
        assert_eq!(ui.drafts, drafts);
        assert_eq!(ui.chat_input, "unrelated draft");
    }
}

#[test]
fn wave2_discard_preparation_rejection_on_retry_cannot_erase_prior_durable_send() {
    // These producers precede prepare_fanout in THIS attempt only. A previous
    // attempt with the same logical ID may already have prepared ciphertext.
    // OlmMessage is the existing UI notification of that earlier preparation;
    // this test does not claim to construct or inspect a real OlmStore.
    for reason in [
        OlmSendFailure::NoDevices,
        OlmSendFailure::TooManyDevices,
        OlmSendFailure::QueueFull,
        OlmSendFailure::NotReady,
    ] {
        let mut ui = ready_ui();
        queue_olm_send(&mut ui, FIRST, "retained original").unwrap();
        process_olm_event(&mut ui, &prepared(FIRST, "retained original"));
        fail_send(&mut ui, OlmSendFailure::GatewayRejected);
        queue_olm_send(&mut ui, FIRST, "retained original").unwrap();
        fail_send(&mut ui, reason);
        let pending = format!("{:?}", ui.olm_outbox[FIRST]);
        assert_retained_discard_error(crate::ui::home::send::discard_failed(&mut ui, FIRST));
        assert_eq!(format!("{:?}", ui.olm_outbox[FIRST]), pending, "{reason:?}");
        assert_eq!(ui.dm_messages[&format!("olm:{ACCOUNT}")].len(), 1);
        assert_eq!(
            ui.dm_messages[&format!("olm:{ACCOUNT}")][0].message_id,
            FIRST
        );
    }
}

#[test]
fn wave2_discard_restored_or_unknown_failure_is_not_proof_of_preparation_absence() {
    for reason in [
        "Not sent. Retry when you are ready.",
        "",
        "unrecognized failure",
    ] {
        let mut ui = ready_ui();
        queue_olm_send(&mut ui, FIRST, "retained original").unwrap();
        ui.olm_outbox.get_mut(FIRST).unwrap().state = DmDelivery::Failed(reason.into());
        ui.olm_outbox.get_mut(FIRST).unwrap().session_id = None;
        assert_retained_discard_error(crate::ui::home::send::discard_failed(&mut ui, FIRST));
        assert_eq!(
            ui.olm_outbox[FIRST].state,
            DmDelivery::Failed(reason.into())
        );
        assert_eq!(ui.dm_messages[&format!("olm:{ACCOUNT}")].len(), 1);
    }
}

#[test]
fn wave2_discard_refuses_sending_sent_and_unknown_messages_without_mutation() {
    let mut ui = ready_ui();
    queue_olm_send(&mut ui, FIRST, "sending").unwrap();
    queue_olm_send(&mut ui, SECOND, "accepted").unwrap();
    process_olm_event(
        &mut ui,
        &NetEvent::OlmSendState {
            session_id: "current".into(),
            recipient_account_id: ACCOUNT.into(),
            message_id: SECOND.into(),
            state: OlmDeliveryState::Sent,
        },
    );
    ui.remember_draft("keep me".into());
    for id in [FIRST, SECOND, "unknown-message"] {
        assert!(crate::ui::home::send::discard_failed(&mut ui, id).is_err());
        assert_eq!(ui.olm_outbox.len(), 2);
        assert!(matches!(ui.olm_outbox[FIRST].state, DmDelivery::Sending));
        assert!(matches!(ui.olm_outbox[SECOND].state, DmDelivery::Sent));
        assert_eq!(ui.dm_messages[&format!("olm:{ACCOUNT}")].len(), 2);
        assert_eq!(ui.chat_input, "keep me");
    }
}

fn prepared(id: &str, content: &str) -> NetEvent {
    NetEvent::OlmMessage {
        session_id: "current".into(),
        message: vnox_client::crypto::store::OlmMessage {
            message_id: id.into(),
            sender_account_id: OWN.into(),
            recipient_account_id: ACCOUNT.into(),
            sender_device_id: "aa".repeat(32),
            recipient_device_id: "bb".repeat(32),
            content: content.into(),
            timestamp: 1_000,
        },
    }
}

#[test]
fn wave2_submit_echoes_immediately_and_keeps_payload_outside_composer() {
    let mut ui = ready_ui();
    let command = queue_olm_send(&mut ui, FIRST, "secret draft").unwrap();
    assert!(
        matches!(command, NetCommand::ForSession { session_id, .. } if session_id == "current")
    );
    let row = &ui.dm_messages[&format!("olm:{ACCOUNT}")][0];
    assert_eq!(row.message_id, FIRST);
    assert_eq!(row.content, "secret draft");
    assert!(ui.chat_input.is_empty());
    assert_eq!(ui.olm_outbox[FIRST].content, "secret draft");
    assert!(matches!(ui.olm_outbox[FIRST].state, DmDelivery::Sending));
}

#[test]
fn wave2_two_identical_texts_have_independent_ids_and_acceptance() {
    let mut ui = ready_ui();
    queue_olm_send(&mut ui, FIRST, "same text").unwrap();
    ui.remember_draft("same text".into());
    queue_olm_send(&mut ui, SECOND, "same text").unwrap();
    ui.remember_draft("a third unsent draft".into());
    process_olm_event(&mut ui, &prepared(FIRST, "same text"));
    process_olm_event(&mut ui, &prepared(FIRST, "same text"));
    assert!(matches!(ui.olm_outbox[FIRST].state, DmDelivery::Sending));
    assert!(matches!(ui.olm_outbox[SECOND].state, DmDelivery::Sending));
    process_olm_event(
        &mut ui,
        &NetEvent::OlmSendState {
            session_id: "current".into(),
            recipient_account_id: ACCOUNT.into(),
            message_id: FIRST.into(),
            state: OlmDeliveryState::Sent,
        },
    );
    let rows = &ui.dm_messages[&format!("olm:{ACCOUNT}")];
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].message_id, FIRST);
    assert_eq!(rows[1].message_id, SECOND);
    assert!(matches!(ui.olm_outbox[FIRST].state, DmDelivery::Sent));
    assert!(matches!(ui.olm_outbox[SECOND].state, DmDelivery::Sending));
    assert_eq!(ui.chat_input, "a third unsent draft");
}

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
