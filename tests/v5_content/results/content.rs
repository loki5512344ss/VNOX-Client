use vnox_client::proto::types::{
    ForumRequest, MediaControl, NetCommand, NetEvent, NodeSettingsRequest, WebhookOperation,
    WebhookRequest,
};
use vnox_client::proto::v5::{self, server_frame};

fn wire_hook(revoked: bool) -> v5::WebhookInfo {
    v5::WebhookInfo {
        id: "h".into(),
        channel_id: "c".into(),
        name: "Hook".into(),
        direction: v5::WebhookDirection::Incoming as i32,
        provider: v5::WebhookProvider::Github as i32,
        endpoint: String::new(),
        created_at: 10,
        revoked,
        suspended_reason: String::new(),
    }
}

fn webhook_command(operation: WebhookOperation, request: WebhookRequest) -> NetCommand {
    NetCommand::Webhook { operation, request }
}

#[tokio::test]
async fn webhook_attachment_profile_node_and_forum_results_map_to_existing_events() {
    let mut h = crate::support::Harness::new();
    let create = h
        .send(&webhook_command(
            WebhookOperation::Create,
            WebhookRequest {
                channel_id: "c".into(),
                name: "Hook".into(),
                direction: "incoming".into(),
                provider: "github".into(),
                request_id: "local-create".into(),
                ..Default::default()
            },
        ))
        .await;
    let event = h
        .respond(
            create.request_id,
            server_frame::Body::CreateWebhookResult(v5::CreateWebhookResult {
                hook: Some(wire_hook(false)),
                secret: "a".repeat(64),
            }),
        )
        .await
        .unwrap();
    match event {
        NetEvent::WebhookResult(result) => {
            assert_eq!(result.request_id, "local-create");
            assert_eq!(result.secret, "a".repeat(64));
            let hook = result.hook.unwrap();
            assert_eq!(hook.id, "h");
            assert_eq!(hook.direction, "incoming");
            assert_eq!(hook.provider, "github");
        }
        other => panic!("unexpected {other:?}"),
    }

    let list = h
        .send(&webhook_command(
            WebhookOperation::List,
            WebhookRequest {
                channel_id: "c".into(),
                request_id: "local-list".into(),
                ..Default::default()
            },
        ))
        .await;
    let event = h
        .respond(
            list.request_id,
            server_frame::Body::ListWebhooksResult(v5::ListWebhooksResult {
                hooks: vec![wire_hook(false)],
            }),
        )
        .await
        .unwrap();
    assert!(matches!(
        event,
        NetEvent::WebhookList(result)
            if result.request_id == "local-list" && result.hooks.len() == 1
    ));

    let rotate = h
        .send(&webhook_command(
            WebhookOperation::Rotate,
            WebhookRequest {
                id: "h".into(),
                request_id: "local-rotate".into(),
                ..Default::default()
            },
        ))
        .await;
    let event = h
        .respond(
            rotate.request_id,
            server_frame::Body::RotateWebhookResult(v5::RotateWebhookResult {
                hook: Some(wire_hook(false)),
                secret: "b".repeat(64),
            }),
        )
        .await
        .unwrap();
    assert!(matches!(
        event,
        NetEvent::WebhookResult(result)
            if result.request_id == "local-rotate" && result.secret == "b".repeat(64)
    ));

    let revoke = h
        .send(&webhook_command(
            WebhookOperation::Revoke,
            WebhookRequest {
                id: "h".into(),
                request_id: "local-revoke".into(),
                ..Default::default()
            },
        ))
        .await;
    let event = h
        .respond(
            revoke.request_id,
            server_frame::Body::RevokeWebhookResult(v5::RevokeWebhookResult {
                hook: Some(wire_hook(true)),
            }),
        )
        .await
        .unwrap();
    assert!(matches!(
        event,
        NetEvent::WebhookResult(result)
            if result.request_id == "local-revoke"
                && result.secret.is_empty()
                && result
                    .hook
                    .as_ref()
                    .is_some_and(|hook| hook.revoked)
    ));

    let media = h
        .send(&NetCommand::MediaControl(MediaControl {
            action: 1,
            channel_id: "voice".into(),
            ..Default::default()
        }))
        .await;
    assert!(
        h.respond(
            media.request_id,
            server_frame::Body::ControlMediaResult(v5::ControlMediaResult {}),
        )
        .await
        .is_none()
    );

    let upload = h
        .send(&NetCommand::AttachmentUpload {
            request_id: "upload-1".into(),
            channel_id: "c".into(),
            data: vec![1, 2],
        })
        .await;
    let event = h
        .respond(
            upload.request_id,
            server_frame::Body::UploadAttachmentResult(v5::UploadAttachmentResult {
                channel_id: "c".into(),
                attachment_id: "a".into(),
                mime: "image/png".into(),
            }),
        )
        .await
        .unwrap();
    assert!(matches!(
        event,
        NetEvent::AttachmentResult(result)
            if result.request_id == "upload-1"
                && result.attachment_id == "a"
                && result.mime == "image/png"
                && result.data.is_empty()
                && result.error.is_empty()
    ));

    let fetch = h
        .send(&NetCommand::AttachmentFetch {
            request_id: "fetch-1".into(),
            channel_id: "c".into(),
            attachment_id: "a".into(),
        })
        .await;
    let event = h
        .respond(
            fetch.request_id,
            server_frame::Body::FetchAttachmentResult(v5::FetchAttachmentResult {
                channel_id: "c".into(),
                attachment_id: "a".into(),
                mime: "image/png".into(),
                data: vec![9, 8],
            }),
        )
        .await
        .unwrap();
    assert!(matches!(
        event,
        NetEvent::AttachmentResult(result)
            if result.request_id == "fetch-1" && result.data == vec![9, 8]
    ));

    let profile = h.send_profile(vec![1; 4]).await;
    assert!(
        h.respond(
            profile.request_id,
            server_frame::Body::UpdateProfileResult(v5::UpdateProfileResult {}),
        )
        .await
        .is_none()
    );

    let node = h
        .send(&NetCommand::NodeSettingsRequest(NodeSettingsRequest {
            request_id: "node-1".into(),
            update: false,
            display_name: String::new(),
            description: String::new(),
        }))
        .await;
    let event = h
        .respond(
            node.request_id,
            server_frame::Body::UpdateNodeSettingsResult(v5::UpdateNodeSettingsResult {
                display_name: "Node".into(),
                description: "Desc".into(),
            }),
        )
        .await
        .unwrap();
    match event {
        NetEvent::NodeSettingsResult { result, .. } => {
            assert_eq!(result.request_id, "node-1");
            assert_eq!(result.display_name, "Node");
            assert_eq!(result.description, "Desc");
            assert_eq!(result.error_code, 0);
            assert!(result.error.is_empty());
        }
        other => panic!("unexpected {other:?}"),
    }

    let forum = h
        .send(&NetCommand::ForumRequest(ForumRequest {
            request_id: "forum-1".into(),
            operation: v5::ForumOperation::List as i32,
            channel_id: "forum".into(),
            limit: 20,
            ..Default::default()
        }))
        .await;
    let event = h
        .respond(
            forum.request_id,
            server_frame::Body::ManageForumResult(v5::ManageForumResult {
                operation: v5::ForumOperation::List as i32,
                channel_id: "forum".into(),
                topics: vec![v5::ForumTopic {
                    topic_id: "t".into(),
                    channel_id: "forum".into(),
                    title: "Topic".into(),
                    ..Default::default()
                }],
                has_more: true,
                ..Default::default()
            }),
        )
        .await
        .unwrap();
    match event {
        NetEvent::ForumResult(result) => {
            assert_eq!(result.request_id, "forum-1");
            assert_eq!(result.operation, v5::ForumOperation::List as i32);
            assert_eq!(result.topics.len(), 1);
            assert!(result.has_more);
            assert_eq!(result.error_code, 0);
            assert!(result.error.is_empty());
        }
        other => panic!("unexpected {other:?}"),
    }
}
