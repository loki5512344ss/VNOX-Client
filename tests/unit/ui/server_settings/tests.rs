use super::{ConnState, NetCommand, NetEvent, UiState, open, receive, request};
use crate::proto::types::NodeSettingsResult;

fn ui() -> UiState {
    UiState {
        node_admin: true,
        node_settings_supported: true,
        conn: ConnState::Connected {
            session_id: "s".into(),
            node_name: "Old".into(),
        },
        central_account: Some(crate::net::account::AccountSummary {
            user_id: "u".into(),
            handle: "h".into(),
            display_name: "H".into(),
            avatar_url: None,
            profile_complete: false,
        }),
        ..Default::default()
    }
}
fn pending_id(ui: &UiState) -> String {
    ui.server_settings.pending.as_ref().unwrap().id.clone()
}
fn result(id: &str, name: &str, code: u32) -> NetEvent {
    NetEvent::NodeSettingsResult {
        session_id: "s".into(),
        result: NodeSettingsResult {
            request_id: id.into(),
            display_name: name.into(),
            description: String::new(),
            error_code: code,
            error: if code == 0 {
                String::new()
            } else {
                "denied".into()
            },
        },
    }
}
#[test]
fn unsupported_or_non_admin_sessions_send_nothing() {
    let mut a = ui();
    a.node_settings_supported = false;
    assert!(open(&mut a).is_none());
    let mut b = ui();
    b.node_admin = false;
    assert!(open(&mut b).is_none());
}
#[test]
fn name_changes_only_after_matching_ack_and_errors_keep_the_draft() {
    let mut ui = ui();
    assert!(matches!(open(&mut ui), Some(NetCommand::ForSession { .. })));
    let load = pending_id(&ui);
    receive(&mut ui, &result(&load, "Old", 0));
    ui.server_settings.name = "New".into();
    ui.server_settings.dirty = true;
    assert!(request(&mut ui, true).is_some());
    let save = pending_id(&ui);
    receive(&mut ui, &result("unrelated", "Hijack", 0));
    assert!(ui.server_settings.pending.is_some());
    receive(&mut ui, &result(&save, "", 7));
    assert!(ui.server_settings.pending.is_none());
    assert_eq!(ui.server_settings.name, "New");
    assert!(!ui.server_settings.error.is_empty());
    assert!(request(&mut ui, true).is_some());
    let retry = pending_id(&ui);
    receive(&mut ui, &result(&retry, "New", 0));
    assert!(matches!(&ui.conn, ConnState::Connected { node_name, .. } if node_name == "New"));
    assert!(!ui.server_settings.dirty);
}
#[test]
fn results_from_another_session_are_ignored() {
    let mut ui = ui();
    open(&mut ui);
    let id = pending_id(&ui);
    let NetEvent::NodeSettingsResult { result, .. } = result(&id, "Evil", 0) else {
        unreachable!()
    };
    receive(
        &mut ui,
        &NetEvent::NodeSettingsResult {
            session_id: "old-session".into(),
            result,
        },
    );
    assert!(ui.server_settings.pending.is_some());
    assert!(matches!(&ui.conn, ConnState::Connected { node_name, .. } if node_name == "Old"));
}
