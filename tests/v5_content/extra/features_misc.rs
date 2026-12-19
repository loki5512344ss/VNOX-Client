use crate::support::Harness;
use vnox_client::net::features::webhooks::{Controller, Error as WebhookError, Scope};
use vnox_client::proto::types::{MediaControl, NetCommand, NetEvent, NodeSettingsRequest};
use vnox_client::proto::v5::{self, ErrorCode, server_frame};

#[tokio::test]
async fn fetch_attachment_error_keeps_attachment_correlation_and_media_errors_are_top_level() {
    let mut h = Harness::new();
    let frame = h
        .send(&NetCommand::AttachmentFetch {
            request_id: "attachment:1:chan:att".into(),
            channel_id: "chan".into(),
            attachment_id: "att".into(),
        })
        .await;
    let event = h
        .respond_error(frame.request_id, ErrorCode::NotFound, "image not found")
        .await
        .unwrap();
    assert!(matches!(
        event,
        NetEvent::AttachmentResult(result)
            if result.request_id == "attachment:1:chan:att"
                && result.channel_id == "chan"
                && result.attachment_id == "att"
                && result.error == "image not found"
                && result.data.is_empty()
                && result.mime.is_empty()
    ));

    let frame = h
        .send(&NetCommand::MediaControl(MediaControl {
            action: 1,
            channel_id: "voice".into(),
            ..Default::default()
        }))
        .await;
    let event = h
        .respond_error(frame.request_id, ErrorCode::Forbidden, "media: denied")
        .await
        .unwrap();
    assert!(matches!(
        event,
        NetEvent::Error { code, message }
            if code == ErrorCode::Forbidden as u32 && message == "media: denied"
    ));
}

#[tokio::test]
async fn profile_update_has_no_pending_and_failure_is_top_level() {
    let mut h = Harness::new();
    let frame = h.send_profile(vec![1, 2, 3]).await;
    assert!(
        h.respond(
            frame.request_id,
            server_frame::Body::UpdateProfileResult(v5::UpdateProfileResult {}),
        )
        .await
        .is_none()
    );
    let frame = h.send_profile(vec![4, 5]).await;
    let event = h
        .respond_error(frame.request_id, ErrorCode::AuthFailed, "bad proof")
        .await
        .unwrap();
    assert!(matches!(
        event,
        NetEvent::Error { code, message }
            if code == ErrorCode::AuthFailed as u32 && message == "bad proof"
    ));
}

#[tokio::test]
async fn disconnect_response_is_consumed_and_errors_stay_top_level() {
    let mut h = Harness::new();
    let frame = h.send(&NetCommand::Disconnect).await;
    assert!(
        h.respond(
            frame.request_id,
            server_frame::Body::Disconnect(v5::Disconnect {
                reason: "bye".into()
            }),
        )
        .await
        .is_none()
    );
    let frame = h.send(&NetCommand::Disconnect).await;
    let event = h
        .respond_error(frame.request_id, ErrorCode::InvalidRequest, "bad")
        .await
        .unwrap();
    assert!(matches!(
        event,
        NetEvent::Error { code, message }
            if code == ErrorCode::InvalidRequest as u32 && message == "bad"
    ));
}

#[tokio::test]
async fn node_settings_push_does_not_consume_pending_and_result_keeps_request_id() {
    let mut h = Harness::new();
    let frame = h
        .send(&NetCommand::NodeSettingsRequest(NodeSettingsRequest {
            request_id: "node-1".into(),
            update: true,
            display_name: "New".into(),
            description: "Desc".into(),
        }))
        .await;
    let push = h
        .respond(
            0,
            server_frame::Body::NodeSettingsUpdatedEvent(v5::NodeSettingsUpdatedEvent {
                display_name: "Node".into(),
                description: "Desc".into(),
            }),
        )
        .await
        .unwrap();
    assert!(matches!(
        push,
        NetEvent::NodeSettingsResult { session_id, result }
            if session_id.is_empty()
                && result.request_id.is_empty()
                && result.display_name == "Node"
                && result.description == "Desc"
                && result.error_code == 0
                && result.error.is_empty()
    ));
    let event = h
        .respond(
            frame.request_id,
            server_frame::Body::UpdateNodeSettingsResult(v5::UpdateNodeSettingsResult {
                display_name: "Node".into(),
                description: "Desc".into(),
            }),
        )
        .await
        .unwrap();
    assert!(matches!(
        event,
        NetEvent::NodeSettingsResult { session_id, result }
            if session_id.is_empty()
                && result.request_id == "node-1"
                && result.display_name == "Node"
                && result.description == "Desc"
                && result.error_code == 0
                && result.error.is_empty()
    ));
}

#[test]
fn webhook_controller_maps_v5_error_codes() {
    let mut controller = Controller::default();
    let scope = Scope {
        connection: 1,
        channel_id: "target".into(),
        channel_name: "target".into(),
        guild_id: "guild".into(),
    };
    let request_id = |command: NetCommand| match command {
        NetCommand::Webhook { request, .. } => request.request_id,
        other => panic!("unexpected {other:?}"),
    };
    let id = request_id(controller.open(scope, true).unwrap());
    assert!(controller.receive_list(&id, vec![]));
    let id = request_id(controller.refresh().unwrap());
    assert!(controller.receive_error(&id, ErrorCode::Forbidden as u32));
    assert_eq!(controller.error(), Some(WebhookError::PermissionDenied));
    assert!(!controller.allowed());
    let id = request_id(controller.refresh().unwrap());
    assert!(controller.receive_error(&id, ErrorCode::RateLimited as u32));
    assert_eq!(controller.error(), Some(WebhookError::RateLimited));
    let id = request_id(controller.refresh().unwrap());
    assert!(controller.receive_error(&id, ErrorCode::Internal as u32));
    assert_eq!(controller.error(), Some(WebhookError::RequestFailed));
}
