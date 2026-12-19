use vnox_client::proto::types::{
    ForumRequest, MediaControl, NetCommand, NodeSettingsRequest, WebhookOperation, WebhookRequest,
};
use vnox_client::proto::v5::{self, client_frame::Body as Out};

#[tokio::test]
async fn content_feature_requests_use_typed_v5_bodies() {
    let mut h = crate::support::Harness::new();
    let cases: Vec<(NetCommand, Out)> = vec![
        (
            NetCommand::Webhook {
                operation: WebhookOperation::Create,
                request: WebhookRequest {
                    channel_id: "c".into(),
                    name: "Hook".into(),
                    direction: "incoming".into(),
                    provider: "github".into(),
                    endpoint: String::new(),
                    request_id: "local-1".into(),
                    ..Default::default()
                },
            },
            Out::CreateWebhook(v5::CreateWebhook {
                channel_id: "c".into(),
                name: "Hook".into(),
                direction: v5::WebhookDirection::Incoming as i32,
                provider: v5::WebhookProvider::Github as i32,
                endpoint: String::new(),
            }),
        ),
        (
            NetCommand::Webhook {
                operation: WebhookOperation::List,
                request: WebhookRequest {
                    channel_id: "c".into(),
                    request_id: "local-2".into(),
                    ..Default::default()
                },
            },
            Out::ListWebhooks(v5::ListWebhooks {
                channel_id: "c".into(),
            }),
        ),
        (
            NetCommand::Webhook {
                operation: WebhookOperation::Rotate,
                request: WebhookRequest {
                    id: "h".into(),
                    request_id: "local-3".into(),
                    ..Default::default()
                },
            },
            Out::RotateWebhook(v5::RotateWebhook { id: "h".into() }),
        ),
        (
            NetCommand::Webhook {
                operation: WebhookOperation::Revoke,
                request: WebhookRequest {
                    id: "h".into(),
                    request_id: "local-4".into(),
                    ..Default::default()
                },
            },
            Out::RevokeWebhook(v5::RevokeWebhook { id: "h".into() }),
        ),
        (
            NetCommand::MediaControl(MediaControl {
                action: 5,
                channel_id: "voice".into(),
                share_id: "share".into(),
                target_session_id: "peer".into(),
                body: "sdp".into(),
                mline_index: 1,
                application_audio: true,
                microphone: false,
            }),
            Out::ControlMedia(v5::ControlMedia {
                action: v5::MediaAction::Offer as i32,
                channel_id: "voice".into(),
                share_id: "share".into(),
                target_session_id: "peer".into(),
                body: "sdp".into(),
                mline_index: 1,
                application_audio: true,
                microphone: false,
            }),
        ),
        (
            NetCommand::NodeSettingsRequest(NodeSettingsRequest {
                request_id: "req".into(),
                update: true,
                display_name: "Node".into(),
                description: "Desc".into(),
            }),
            Out::UpdateNodeSettings(v5::UpdateNodeSettings {
                update: true,
                display_name: "Node".into(),
                description: "Desc".into(),
            }),
        ),
        (
            NetCommand::ForumRequest(ForumRequest {
                request_id: "forum-1".into(),
                operation: v5::ForumOperation::Create as i32,
                channel_id: "forum".into(),
                topic_id: "topic".into(),
                title: "Title".into(),
                content: "Body".into(),
                offset: 0,
                limit: 20,
                message_id: "msg".into(),
            }),
            Out::ManageForum(v5::ManageForum {
                operation: v5::ForumOperation::Create as i32,
                channel_id: "forum".into(),
                topic_id: "topic".into(),
                title: "Title".into(),
                content: "Body".into(),
                offset: 0,
                limit: 20,
                message_id: "msg".into(),
            }),
        ),
        (
            NetCommand::AttachmentUpload {
                request_id: "upload".into(),
                channel_id: "c".into(),
                data: vec![1, 2, 3],
            },
            Out::UploadAttachment(v5::UploadAttachment {
                channel_id: "c".into(),
                data: vec![1, 2, 3],
            }),
        ),
        (
            NetCommand::AttachmentFetch {
                request_id: "fetch".into(),
                channel_id: "c".into(),
                attachment_id: "a".into(),
            },
            Out::FetchAttachment(v5::FetchAttachment {
                channel_id: "c".into(),
                attachment_id: "a".into(),
            }),
        ),
        (
            NetCommand::Disconnect,
            Out::Disconnect(v5::Disconnect {
                reason: "bye".into(),
            }),
        ),
    ];
    for (index, (command, expected)) in cases.into_iter().enumerate() {
        let frame = h.send(&command).await;
        assert_ne!(frame.request_id, 0);
        assert_eq!(frame.body, Some(expected), "command {index} mismatch");
        assert!(!matches!(frame.body, Some(Out::Legacy(_))));
    }
}

#[tokio::test]
async fn profile_update_uses_typed_body() {
    let mut h = crate::support::Harness::new();
    let frame = h.send_profile(vec![7, 8, 9]).await;
    assert_ne!(frame.request_id, 0);
    assert_eq!(
        frame.body,
        Some(Out::UpdateProfile(v5::UpdateProfile {
            account_proof: vec![7, 8, 9],
        }))
    );
}
