use vnox_client::proto::types::{
    ForumRequest, NetCommand, NetEvent, NodeSettingsRequest, WebhookOperation, WebhookRequest,
};
use vnox_client::proto::v5::{self, ErrorCode};

#[tokio::test]
async fn guild_errors_map_to_top_level_error_codes() {
    let mut h = crate::support::Harness::new();
    let frame = h
        .send(&NetCommand::GuildCreate {
            name: "Guild".into(),
        })
        .await;
    let event = h
        .respond_error(frame.request_id, ErrorCode::Forbidden, "denied")
        .await
        .unwrap();
    assert!(matches!(
        event,
        NetEvent::Error { code, message }
            if code == ErrorCode::Forbidden as u32 && message == "denied"
    ));

    let frame = h.send(&NetCommand::GuildList).await;
    let event = h
        .respond_error(frame.request_id, ErrorCode::CapabilityRequired, "")
        .await
        .unwrap();
    assert!(matches!(
        event,
        NetEvent::Error { code, message }
            if code == ErrorCode::CapabilityRequired as u32 && !message.is_empty()
    ));
}

#[tokio::test]
async fn webhook_forum_attachment_and_node_errors_keep_ui_correlation() {
    let mut h = crate::support::Harness::new();

    let frame = h
        .send(&NetCommand::Webhook {
            operation: WebhookOperation::Create,
            request: WebhookRequest {
                channel_id: "c".into(),
                request_id: "hook-req".into(),
                ..Default::default()
            },
        })
        .await;
    let event = h
        .respond_error(frame.request_id, ErrorCode::Forbidden, "permission")
        .await
        .unwrap();
    assert!(matches!(
        event,
        NetEvent::WebhookError(result)
            if result.request_id == "hook-req"
                && result.code == ErrorCode::Forbidden as u32
                && result.message == "permission"
    ));

    let frame = h
        .send(&NetCommand::ForumRequest(ForumRequest {
            request_id: "forum-req".into(),
            operation: v5::ForumOperation::Open as i32,
            channel_id: "forum".into(),
            topic_id: "topic".into(),
            ..Default::default()
        }))
        .await;
    let event = h
        .respond_error(frame.request_id, ErrorCode::NotFound, "missing topic")
        .await
        .unwrap();
    match event {
        NetEvent::ForumResult(result) => {
            assert_eq!(result.request_id, "forum-req");
            assert_eq!(result.operation, v5::ForumOperation::Open as i32);
            assert_eq!(result.channel_id, "forum");
            assert_eq!(result.topic_id, "topic");
            assert_eq!(result.error_code, ErrorCode::NotFound as u32);
            assert_eq!(result.error, "missing topic");
            assert!(result.topics.is_empty() && result.posts.is_empty());
        }
        other => panic!("unexpected {other:?}"),
    }

    let frame = h
        .send(&NetCommand::AttachmentUpload {
            request_id: "upload-req".into(),
            channel_id: "c".into(),
            data: vec![1],
        })
        .await;
    let event = h
        .respond_error(frame.request_id, ErrorCode::PayloadTooLarge, "too large")
        .await
        .unwrap();
    assert!(matches!(
        event,
        NetEvent::AttachmentResult(result)
            if result.request_id == "upload-req"
                && result.channel_id == "c"
                && result.error == "too large"
                && result.data.is_empty()
    ));

    let frame = h
        .send(&NetCommand::NodeSettingsRequest(NodeSettingsRequest {
            request_id: "node-req".into(),
            update: true,
            display_name: "Node".into(),
            description: String::new(),
        }))
        .await;
    let event = h
        .respond_error(frame.request_id, ErrorCode::Forbidden, "admin only")
        .await
        .unwrap();
    assert!(matches!(
        event,
        NetEvent::NodeSettingsResult { session_id, result }
            if session_id.is_empty()
                && result.request_id == "node-req"
                && result.error_code == ErrorCode::Forbidden as u32
                && result.error == "admin only"
    ));
}

#[tokio::test]
async fn unknown_error_codes_become_internal_and_errors_clear_only_matching_pending() {
    let mut h = crate::support::Harness::new();
    let first = h
        .send(&NetCommand::GuildCreate {
            name: "First".into(),
        })
        .await;
    let second = h.send(&NetCommand::GuildList).await;
    let unrelated = h.respond_raw_error(9999, 4242, "mystery").await.unwrap();
    assert!(matches!(
        unrelated,
        NetEvent::Error { code, .. } if code == ErrorCode::Internal as u32
    ));

    let event = h
        .respond_raw_error(second.request_id, 4242, "mystery")
        .await
        .unwrap();
    assert!(matches!(
        event,
        NetEvent::Error { code, message }
            if code == ErrorCode::Internal as u32 && message == "mystery"
    ));

    let event = h
        .respond(
            first.request_id,
            vnox_client::proto::v5::server_frame::Body::CreateGuildResult(
                vnox_client::proto::v5::CreateGuildResult {
                    guild: Some(vnox_client::proto::v5::GuildInfo {
                        id: "g".into(),
                        name: "First".into(),
                        owner_id: "owner".into(),
                        member_count: 1,
                        created_at: 0,
                    }),
                },
            ),
        )
        .await
        .unwrap();
    assert!(matches!(event, NetEvent::GuildCreated { guild_id, .. } if guild_id == "g"));
}
