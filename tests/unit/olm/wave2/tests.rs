//! Wave 2 behavior regressions, exercised through the live Olm UI boundaries.
use super::{ACCOUNT, OWN, ready_ui};
use crate::ui::home::display::names::account_name;
use crate::ui::home::olm::{begin_olm_scope, olm_send_command, process_olm_event};
use crate::ui::state::{ConnState, FriendState};
use vnox_client::proto::types::NetEvent;

const FIRST: &str = "33333333-3333-4333-8333-333333333333";
const SECOND: &str = "44444444-4444-4444-8444-444444444444";

#[path = "../wave2_send/tests/mod.rs"]
mod sends;

#[path = "../wave2_security/tests.rs"]
mod security;

#[path = "../../home/reply/tests.rs"]
mod reply;

fn incoming() -> NetEvent {
    NetEvent::OlmMessage {
        session_id: "current".into(),
        message: vnox_client::crypto::store::OlmMessage {
            message_id: FIRST.into(),
            sender_account_id: ACCOUNT.into(),
            recipient_account_id: OWN.into(),
            sender_device_id: "bb".repeat(32),
            recipient_device_id: "aa".repeat(32),
            content: "previous conversation".into(),
            timestamp: 1_000,
        },
    }
}

#[test]
fn wave2_an_earlier_pending_send_does_not_block_a_distinct_message() {
    let mut ui = ready_ui();
    ui.dm_conversations[0].pending_message = Some((FIRST.into(), "first".into()));
    ui.remember_draft("second".into());
    assert!(
        olm_send_command(&ui, SECOND, "second").is_ok(),
        "a second message must enter the ordered queue while the first awaits keys"
    );
}

#[test]
fn wave2_size_limit_counts_utf8_bytes_before_queueing() {
    let mut ui = ready_ui();
    let limit = "я".repeat(4_096);
    assert!(olm_send_command(&ui, FIRST, &limit).is_ok());
    let oversized = format!("{limit}a");
    ui.remember_draft(oversized.clone());
    assert!(
        olm_send_command(&ui, FIRST, &oversized).is_err(),
        "8193 UTF-8 bytes must be rejected before sending"
    );
    assert_eq!(ui.chat_input, oversized);
    assert!(ui.dm_messages.is_empty());
}

#[test]
fn wave2_whitespace_cannot_enter_the_encrypted_queue() {
    let ui = ready_ui();
    for content in ["", " \t\n", "\u{2003}\u{a0}"] {
        assert!(
            olm_send_command(&ui, FIRST, content).is_err(),
            "empty/whitespace submission must have no queued command: {content:?}"
        );
    }
}

#[test]
fn wave2_disconnected_send_keeps_composer_and_thread_untouched() {
    let mut ui = ready_ui();
    ui.conn = ConnState::Disconnected;
    assert!(olm_send_command(&ui, FIRST, "secret draft").is_err());
    assert_eq!(ui.chat_input, "secret draft");
    assert_eq!(
        ui.active_dm_id.as_deref(),
        Some("olm:22222222-2222-4222-8222-222222222222")
    );
    assert!(ui.dm_messages.is_empty());
}

#[test]
fn wave2_technical_warning_does_not_replace_user_feedback() {
    let mut ui = ready_ui();
    ui.status_msg = Some("Connection restored".into());
    let before = ui.status_msg.as_ref().map(ToString::to_string);
    process_olm_event(
        &mut ui,
        &NetEvent::OlmWarning {
            session_id: "current".into(),
            message: "prekey refill deferred".into(),
        },
    );
    assert_eq!(ui.status_msg.as_ref().map(ToString::to_string), before);
}

#[test]
fn wave2_same_gateway_and_identity_reconnect_retains_the_conversation() {
    let mut ui = ready_ui();
    process_olm_event(&mut ui, &incoming());
    begin_olm_scope(&mut ui, "one.example:7600".into(), "aa".repeat(32));
    ui.conn = ConnState::Connected {
        session_id: "replacement".into(),
        node_name: "fixture".into(),
    };
    process_olm_event(
        &mut ui,
        &NetEvent::OlmReady {
            session_id: "replacement".into(),
            account_id: OWN.into(),
        },
    );
    let history = ui.dm_messages.get(&format!("olm:{ACCOUNT}"));
    assert!(
        history.is_some(),
        "reconnect must retain already visible history"
    );
    assert_eq!(history.unwrap()[0].content, "previous conversation");
    assert_eq!(ui.dm_conversations[0].other_nickname, "peer");
    assert_eq!(ui.chat_input, "secret draft");
}

#[test]
fn wave2_new_history_thread_uses_a_known_friend_name() {
    let mut ui = ready_ui();
    ui.dm_conversations.clear();
    ui.friends.push(FriendState {
        user_id: ACCOUNT.into(),
        nickname: "Миша".into(),
    });
    process_olm_event(&mut ui, &incoming());
    assert_eq!(account_name(&ui, ACCOUNT), "Миша");
}

#[test]
fn wave2_new_history_thread_prefers_central_profile_over_friend_nickname() {
    let mut ui = ready_ui();
    ui.dm_conversations.clear();
    ui.friends.push(FriendState {
        user_id: ACCOUNT.into(),
        nickname: "old friend name".into(),
    });
    let device = "bb".repeat(32);
    ui.member_profiles
        .insert(device.clone(), (ACCOUNT.into(), String::new()));
    ui.user_names.insert(device, "Central name".into());
    process_olm_event(&mut ui, &incoming());
    assert_eq!(account_name(&ui, ACCOUNT), "Central name");
}

#[test]
fn wave2_unknown_peer_is_not_presented_as_a_full_account_id() {
    let mut ui = ready_ui();
    ui.dm_conversations.clear();
    process_olm_event(&mut ui, &incoming());
    let name = account_name(&ui, ACCOUNT);
    assert_ne!(
        name, ACCOUNT,
        "full account ID belongs in the profile, not the title"
    );
    assert!(name.contains("2222") && name.contains('…'));
}

#[test]
fn wave2_profile_update_refreshes_an_already_open_dm_name() {
    let mut ui = ready_ui();
    ui.apply_member_profile(vnox_client::proto::types::ProfileUpdated {
        user_id: "bb".repeat(32),
        account_id: ACCOUNT.into(),
        nickname: "Новое имя".into(),
        avatar_url: String::new(),
        issued_at: 100,
    });
    assert_eq!(account_name(&ui, ACCOUNT), "Новое имя");
}

#[test]
fn wave2_locked_or_unavailable_encryption_never_falls_back_to_plaintext() {
    let mut ui = ready_ui();
    ui.olm_ready = None;
    ui.dm_conversations[0].e2ee_enabled = false;
    assert!(olm_send_command(&ui, FIRST, "secret draft").is_err());
    assert_eq!(ui.chat_input, "secret draft");
    assert!(ui.dm_messages.is_empty());
    assert!(ui.dm_conversations[0].pending_message.is_none());
}
