use super::{Controller, Error, Form, Kind, Scope};

use crate::proto::types::NetCommand;
use crate::proto::types::WebhookInfo;
use crate::proto::types::WebhookOperation;
use std::time::{Duration, Instant};
fn scope(channel: &str) -> Scope {
    Scope {
        connection: 1,
        channel_id: channel.into(),
        channel_name: channel.into(),
        guild_id: "guild".into(),
    }
}
fn request_id(command: NetCommand) -> String {
    match command {
        NetCommand::Webhook { request, .. } => request.request_id,
        _ => panic!("management command required"),
    }
}
fn hook(channel: &str) -> WebhookInfo {
    WebhookInfo {
        id: "hook".into(),
        channel_id: channel.into(),
        name: "Builds".into(),
        direction: "incoming".into(),
        provider: "generic".into(),
        ..Default::default()
    }
}
fn authorized() -> Controller {
    let mut c = Controller::default();
    let id = request_id(c.open(scope("target"), true).unwrap());
    assert!(c.receive_list(&id, vec![hook("target")]));
    c
}
#[test]
fn permission_gate_requires_successful_server_response() {
    let mut c = Controller::default();
    let id = request_id(c.open(scope("target"), true).unwrap());
    assert!(!c.allowed());
    assert!(c.receive_error(&id, 5));
    assert!(!c.allowed());
    assert_eq!(c.error(), Some(Error::PermissionDenied));
    assert!(matches!(
        c.create(Form {
            name: "CI".into(),
            kind: Kind::Incoming,
            endpoint: String::new()
        }),
        Err(Error::PermissionDenied)
    ));
    assert!(Controller::default().open(scope("target"), false).is_err());
}
#[test]
fn stale_responses_cannot_change_channel_or_expose_secret() {
    let mut c = authorized();
    let first = request_id(
        c.create(Form {
            name: "CI".into(),
            kind: Kind::Incoming,
            endpoint: String::new(),
        })
        .unwrap(),
    );
    let second = request_id(c.open(scope("other"), true).unwrap());
    assert!(!c.receive_result(&first, Some(hook("target")), "a".repeat(64)));
    assert!(c.secret().is_empty());
    assert!(c.receive_list(&second, vec![]));
    assert!(c.allowed());
    assert_eq!(c.scope().unwrap().channel_id, "other");
}
#[test]
fn secrets_are_ephemeral_and_only_create_or_rotate_can_show_them() {
    let mut c = authorized();
    let id = request_id(
        c.create(Form {
            name: "CI".into(),
            kind: Kind::Incoming,
            endpoint: String::new(),
        })
        .unwrap(),
    );
    assert!(c.receive_result(&id, Some(hook("target")), "a".repeat(64)));
    assert_eq!(c.secret(), "a".repeat(64));
    assert!(matches!(c.refresh(), Err(Error::SecretVisible)));
    c.hide_secret();
    assert!(c.secret().is_empty());
    c.ask_rotate("hook").unwrap();
    let id = request_id(c.confirm().unwrap());
    assert!(c.receive_result(&id, Some(hook("target")), "b".repeat(64)));
    c.close();
    assert!(c.secret().is_empty());
    let id = request_id(c.open(scope("target"), true).unwrap());
    c.receive_list(&id, vec![hook("target")]);
    c.ask_revoke("hook").unwrap();
    let id = request_id(c.confirm().unwrap());
    let mut h = hook("target");
    h.revoked = true;
    assert!(c.receive_result(&id, Some(h), String::new()));
    assert!(c.hooks().is_empty());
}
#[test]
fn revoke_and_rotation_need_explicit_confirmation() {
    let mut c = authorized();
    c.ask_revoke("hook").unwrap();
    assert!(!c.busy());
    assert_eq!(c.confirmation(), Some((true, "hook")));
    c.cancel_confirmation();
    assert!(c.confirm().is_err());
    c.ask_rotate("hook").unwrap();
    match c.confirm().unwrap() {
        NetCommand::Webhook { operation, request } => {
            assert_eq!(operation, WebhookOperation::Rotate);
            assert_eq!(request.id, "hook");
            assert!(!request.request_id.is_empty());
        }
        _ => panic!(),
    }
}
#[test]
fn timeouts_allow_refresh_but_never_apply_late_mutation_results() {
    let mut c = authorized();
    c.ask_rotate("hook").unwrap();
    let id = request_id(c.confirm().unwrap());
    assert!(c.expire(Instant::now() + Duration::from_secs(16)));
    assert_eq!(c.error(), Some(Error::TimedOut));
    assert!(!c.allowed());
    let refresh = request_id(c.refresh().unwrap());
    assert!(!c.receive_result(&id, Some(hook("target")), "b".repeat(64)));
    assert!(c.receive_list(&refresh, vec![hook("target")]));
    assert!(c.secret().is_empty());
}
#[test]
fn cross_channel_or_malformed_server_results_fail_closed() {
    let mut c = Controller::default();
    let id = request_id(c.open(scope("target"), true).unwrap());
    assert!(c.receive_list(&id, vec![hook("other")]));
    assert!(!c.allowed());
    assert_eq!(c.error(), Some(Error::InvalidResponse));
    let id = request_id(c.refresh().unwrap());
    let h = hook("target");
    assert!(c.receive_list(&id, vec![h.clone(), h]));
    assert!(!c.allowed());
}
#[test]
fn validation_is_bounded_and_disconnect_clears_privileges() {
    let mut c = authorized();
    assert!(matches!(
        c.create(Form {
            name: "x".repeat(65),
            kind: Kind::Incoming,
            endpoint: String::new()
        }),
        Err(Error::InvalidName)
    ));
    for endpoint in [
        "http://example.org",
        "https://user@example.org",
        "https://example.org/?token=x",
    ] {
        assert!(matches!(
            c.create(Form {
                name: "CI".into(),
                kind: Kind::Outgoing,
                endpoint: endpoint.into()
            }),
            Err(Error::InvalidEndpoint)
        ));
    }
    c.disconnected();
    assert!(!c.allowed());
    assert!(c.hooks().is_empty());
    assert_eq!(c.error(), Some(Error::Disconnected));
}
