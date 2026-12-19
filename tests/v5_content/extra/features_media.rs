use crate::support::Harness;
use vnox_client::proto::types::{
    MediaControl, NetCommand, NetEvent, WebhookOperation, WebhookRequest,
};
use vnox_client::proto::v5::{self, client_frame::Body as Out, server_frame};

fn create_webhook_request(direction: &str, provider: &str) -> NetCommand {
    NetCommand::Webhook {
        operation: WebhookOperation::Create,
        request: WebhookRequest {
            channel_id: "c".into(),
            name: "Hook".into(),
            direction: direction.into(),
            provider: provider.into(),
            request_id: "req".into(),
            ..Default::default()
        },
    }
}

#[tokio::test]
async fn webhook_direction_and_provider_enum_roundtrip() {
    let mut h = Harness::new();
    for (direction, provider, wire_direction, wire_provider) in [
        (
            "incoming",
            "generic",
            v5::WebhookDirection::Incoming,
            v5::WebhookProvider::Generic,
        ),
        (
            "incoming",
            "github",
            v5::WebhookDirection::Incoming,
            v5::WebhookProvider::Github,
        ),
        (
            "outgoing",
            "generic",
            v5::WebhookDirection::Outgoing,
            v5::WebhookProvider::Generic,
        ),
        (
            " Outgoing ",
            " Generic ",
            v5::WebhookDirection::Outgoing,
            v5::WebhookProvider::Generic,
        ),
        (
            "bogus",
            "bogus",
            v5::WebhookDirection::Unspecified,
            v5::WebhookProvider::Unspecified,
        ),
    ] {
        let frame = h.send(&create_webhook_request(direction, provider)).await;
        assert_eq!(
            frame.body,
            Some(Out::CreateWebhook(v5::CreateWebhook {
                channel_id: "c".into(),
                name: "Hook".into(),
                direction: wire_direction as i32,
                provider: wire_provider as i32,
                endpoint: String::new(),
            }))
        );
    }
    for (wire_direction, wire_provider, direction, provider) in [
        (
            v5::WebhookDirection::Incoming as i32,
            v5::WebhookProvider::Generic as i32,
            "incoming",
            "generic",
        ),
        (
            v5::WebhookDirection::Incoming as i32,
            v5::WebhookProvider::Github as i32,
            "incoming",
            "github",
        ),
        (
            v5::WebhookDirection::Outgoing as i32,
            v5::WebhookProvider::Generic as i32,
            "outgoing",
            "generic",
        ),
        (
            v5::WebhookDirection::Unspecified as i32,
            v5::WebhookProvider::Unspecified as i32,
            "",
            "",
        ),
        (99, 99, "", ""),
    ] {
        let frame = h
            .send(&NetCommand::Webhook {
                operation: WebhookOperation::List,
                request: WebhookRequest {
                    channel_id: "c".into(),
                    request_id: "list".into(),
                    ..Default::default()
                },
            })
            .await;
        let event = h
            .respond(
                frame.request_id,
                server_frame::Body::ListWebhooksResult(v5::ListWebhooksResult {
                    hooks: vec![v5::WebhookInfo {
                        id: "h".into(),
                        channel_id: "c".into(),
                        name: "Hook".into(),
                        direction: wire_direction,
                        provider: wire_provider,
                        ..Default::default()
                    }],
                }),
            )
            .await
            .unwrap();
        match event {
            NetEvent::WebhookList(result) => {
                assert_eq!(result.hooks[0].direction, direction);
                assert_eq!(result.hooks[0].provider, provider);
            }
            other => panic!("unexpected {other:?}"),
        }
    }
}

#[tokio::test]
async fn media_action_values_roundtrip_for_controls_and_events() {
    let mut h = Harness::new();
    for value in 0..=7u32 {
        let frame = h
            .send(&NetCommand::MediaControl(MediaControl {
                action: value,
                channel_id: "voice".into(),
                ..Default::default()
            }))
            .await;
        assert_eq!(
            frame.body,
            Some(Out::ControlMedia(v5::ControlMedia {
                action: value as i32,
                channel_id: "voice".into(),
                ..Default::default()
            }))
        );
    }
    for value in 1..=7u32 {
        let event = h
            .respond(
                0,
                server_frame::Body::MediaEvent(v5::MediaEvent {
                    action: value as i32,
                    channel_id: "voice".into(),
                    share_id: "share".into(),
                    ..Default::default()
                }),
            )
            .await
            .unwrap();
        assert!(matches!(
            event,
            NetEvent::MediaEvent(event)
                if event.action == value && event.channel_id == "voice" && event.share_id == "share"
        ));
    }
}
