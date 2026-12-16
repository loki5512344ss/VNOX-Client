use super::{ACCOUNT, FIRST, ready_ui};
use crate::ui::home::olm::{olm_send_command, process_olm_event, queue_olm_send};
use crate::ui::state::dm::DmDelivery;
use vnox_client::proto::{
    types::{NetEvent, OlmDeliveryState, OlmSendFailure},
    devices::{DeviceBundle, PublicDevice},
};

fn device(id: &str, key: u8) -> PublicDevice {
    PublicDevice {
        account_id: ACCOUNT.into(),
        device_id: id.repeat(32),
        bundle: Some(DeviceBundle {
            identity_ed25519: vec![key; 32],
            identity_curve25519: vec![key; 32],
        }),
    }
}

#[test]
fn wave2_rejected_submission_does_not_create_a_local_row_or_clear_draft() {
    let mut ui = ready_ui();
    ui.olm_ready = None;
    assert!(queue_olm_send(&mut ui, FIRST, "secret draft").is_err());
    assert_eq!(ui.chat_input, "secret draft");
    assert!(ui.dm_messages.is_empty());
    assert!(ui.olm_outbox.is_empty());
}

fn change(old: PublicDevice, new: PublicDevice) -> NetEvent {
    NetEvent::OlmIdentityChanged {
        session_id: "current".into(),
        expected: old,
        replacement: new,
    }
}

fn trust(session: &str, device: PublicDevice, accepted: bool) -> NetEvent {
    NetEvent::OlmTrustResult {
        session_id: session.into(),
        device,
        accepted,
    }
}

#[test]
fn wave2_each_changed_device_requires_its_own_exact_trust_before_sending() {
    let mut ui = ready_ui();
    let first = device("bb", 2);
    let second = device("cc", 4);
    process_olm_event(&mut ui, &change(device("bb", 1), first.clone()));
    process_olm_event(&mut ui, &change(device("cc", 3), second.clone()));
    assert_eq!(ui.olm_key_changes.len(), 2);
    assert!(olm_send_command(&ui, FIRST, "secret draft").is_err());

    process_olm_event(&mut ui, &trust("current", first, true));
    assert_eq!(ui.olm_key_changes.len(), 1);
    assert_eq!(ui.olm_key_changes.values().next().unwrap().1, second);
    assert!(olm_send_command(&ui, FIRST, "secret draft").is_err());
    assert!(ui.olm_outbox.is_empty());

    process_olm_event(&mut ui, &trust("current", second, true));
    assert!(ui.olm_key_changes.is_empty());
    assert!(olm_send_command(&ui, FIRST, "secret draft").is_ok());
    assert_eq!(ui.chat_input, "secret draft");
    assert!(ui.dm_messages.is_empty(), "trust must not submit the draft");
}

#[test]
fn wave2_stale_or_rejected_trust_keeps_the_current_warning_and_send_block() {
    let mut ui = ready_ui();
    let current = device("bb", 2);
    process_olm_event(&mut ui, &change(device("bb", 1), current.clone()));
    for event in [
        trust("old-session", current.clone(), true),
        trust("current", device("bb", 1), true),
        trust("current", device("cc", 2), true),
        trust("current", current.clone(), false),
    ] {
        process_olm_event(&mut ui, &event);
        assert_eq!(ui.olm_key_changes.len(), 1);
        assert_eq!(ui.olm_key_changes.values().next().unwrap().1, current);
        assert!(olm_send_command(&ui, FIRST, "secret draft").is_err());
        assert_eq!(ui.chat_input, "secret draft");
    }
    assert!(
        ui.dm_error
            .as_ref()
            .is_some_and(|reason| !reason.is_empty())
    );
}

#[test]
fn wave2_typed_failure_then_legacy_rejection_preserves_the_specific_reason() {
    for (reason, expected) in [
        (
            OlmSendFailure::QueueFull,
            "The encrypted send queue is full. Your draft has been kept.",
        ),
        (
            OlmSendFailure::NotReady,
            "Encrypted messaging is not ready. Your draft has been kept.",
        ),
        (
            OlmSendFailure::IdentityChanged,
            "The recipient identity changed. Compare fingerprints before trusting the new key.",
        ),
    ] {
        let mut ui = ready_ui();
        queue_olm_send(&mut ui, FIRST, "retained payload").unwrap();
        process_olm_event(
            &mut ui,
            &NetEvent::OlmSendFailed {
                session_id: "current".into(),
                recipient_account_id: ACCOUNT.into(),
                message_id: FIRST.into(),
                reason,
            },
        );
        let typed = ui.olm_outbox[FIRST].state.clone();
        assert_eq!(typed, DmDelivery::Failed(crate::ui::i18n::text(expected)));
        process_olm_event(
            &mut ui,
            &NetEvent::OlmSendRejected {
                session_id: "current".into(),
                message_id: FIRST.into(),
            },
        );
        assert_eq!(ui.olm_outbox[FIRST].state, typed);
        assert_eq!(ui.olm_outbox[FIRST].content, "retained payload");
    }
}

#[test]
fn wave2_late_legacy_rejection_cannot_revoke_terminal_sent() {
    let mut ui = ready_ui();
    queue_olm_send(&mut ui, FIRST, "accepted payload").unwrap();
    process_olm_event(
        &mut ui,
        &NetEvent::OlmSendState {
            session_id: "current".into(),
            recipient_account_id: ACCOUNT.into(),
            message_id: FIRST.into(),
            state: OlmDeliveryState::Sent,
        },
    );
    process_olm_event(
        &mut ui,
        &NetEvent::OlmSendRejected {
            session_id: "current".into(),
            message_id: FIRST.into(),
        },
    );
    assert_eq!(ui.olm_outbox[FIRST].state, DmDelivery::Sent);
    assert_eq!(ui.dm_messages[&format!("olm:{ACCOUNT}")].len(), 1);
}
