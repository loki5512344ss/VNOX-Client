use super::Preferences;

#[test]
fn late_connected_must_match_pending_target_and_allow_current_target_reconnect() {
    let mut ui = crate::ui::state::UiState {
        olm_scope: Some(("new.example:7600".into(), "aa".repeat(32))),
        ..Default::default()
    };
    ui.connection.pending = Some("new.example:7600".into());
    ui.connection.last_server = Some("old.example:7600".into());
    assert!(!super::accepts_connected(&ui, "old.example:7600", false));
    assert!(!super::accepts_connected(&ui, "old.example:7600", true));
    assert!(super::accepts_connected(&ui, "new.example:7600", false));
    ui.connection.successful();
    assert!(super::accepts_connected(&ui, "new.example:7600", true));
    assert!(!super::accepts_connected(&ui, "new.example:7600", false));
    ui.connection.manually_disconnected = true;
    assert!(!super::accepts_connected(&ui, "new.example:7600", true));
}

#[test]
fn restoration_requires_account_and_auto_reconnect_and_no_manual_leave() {
    let mut p = Preferences {
        last_server: Some("example.org:7600".into()),
        ..Default::default()
    };
    assert!(p.restore_target(false).is_none());
    assert_eq!(p.restore_target(true).as_deref(), Some("example.org:7600"));
    p.auto_reconnect = false;
    assert!(p.restore_target(true).is_none());
    p.auto_reconnect = true;
    p.manually_disconnected = true;
    assert!(p.restore_target(true).is_none());
}
#[test]
fn only_successful_address_survives_serialization() {
    let mut p = Preferences {
        last_server: Some("old.example:7600".into()),
        pending: Some("new.example:7600".into()),
        ..Default::default()
    };
    let loaded: Preferences = serde_json::from_slice(&serde_json::to_vec(&p).unwrap()).unwrap();
    assert_eq!(loaded.last_server.as_deref(), Some("old.example:7600"));
    assert!(loaded.pending.is_none());
    p.successful();
    let loaded: Preferences = serde_json::from_slice(&serde_json::to_vec(&p).unwrap()).unwrap();
    assert_eq!(loaded.last_server.as_deref(), Some("new.example:7600"));
}
#[test]
fn successful_target_uses_transport_normalization() {
    assert_eq!(
        crate::net::trust::parse_address("lnexs://Example.ORG")
            .unwrap()
            .key,
        "example.org:7600"
    );
    assert_eq!(
        crate::net::trust::parse_address("[::1]").unwrap().key,
        "[::1]:7600"
    );
    assert!(crate::net::trust::parse_address("example.org:invalid").is_err());
}
#[test]
fn manual_leave_survives_restart_and_failed_attempt() {
    let mut p = Preferences {
        last_server: Some("example.org:7600".into()),
        manually_disconnected: true,
        pending: Some("failed.example:7600".into()),
        ..Default::default()
    };
    let loaded: Preferences = serde_json::from_slice(&serde_json::to_vec(&p).unwrap()).unwrap();
    assert!(loaded.restore_target(true).is_none());
    p.successful();
    assert_eq!(
        p.restore_target(true).as_deref(),
        Some("failed.example:7600")
    );
}
