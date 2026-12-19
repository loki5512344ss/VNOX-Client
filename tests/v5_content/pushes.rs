use vnox_client::proto::types::{NetCommand, NetEvent};
use vnox_client::proto::v5::{self, server_frame};

#[tokio::test]
async fn content_pushes_use_zero_request_id_and_map_to_existing_events() {
    let mut h = crate::support::Harness::new();

    let event = h
        .respond(
            0,
            server_frame::Body::UserRoleUpdatedEvent(v5::UserRoleUpdatedEvent {
                user_id: "u".into(),
                guild_id: "g".into(),
                color: "#abc".into(),
            }),
        )
        .await
        .unwrap();
    assert!(matches!(
        event,
        NetEvent::UserColor { user_id, color } if user_id == "u" && color == "#abc"
    ));

    let event = h
        .respond(
            0,
            server_frame::Body::MediaEvent(v5::MediaEvent {
                action: v5::MediaAction::Offer as i32,
                channel_id: "voice".into(),
                share_id: "share".into(),
                target_session_id: "peer".into(),
                body: "sdp".into(),
                mline_index: 2,
                application_audio: true,
                microphone: true,
                sender_session_id: "sender".into(),
                publisher_user_id: "owner".into(),
            }),
        )
        .await
        .unwrap();
    match event {
        NetEvent::MediaEvent(event) => {
            assert_eq!(event.action, v5::MediaAction::Offer as u32);
            assert_eq!(event.channel_id, "voice");
            assert_eq!(event.share_id, "share");
            assert_eq!(event.target_session_id, "peer");
            assert_eq!(event.body, "sdp");
            assert_eq!(event.mline_index, 2);
            assert!(event.application_audio && event.microphone);
            assert_eq!(event.sender_session_id, "sender");
            assert_eq!(event.publisher_user_id, "owner");
        }
        other => panic!("unexpected {other:?}"),
    }

    let event = h
        .respond(
            0,
            server_frame::Body::ProfileUpdatedEvent(v5::ProfileUpdatedEvent {
                user_id: "device".into(),
                account_id: "account".into(),
                nickname: "Name".into(),
                avatar_url: "/avatar".into(),
                issued_at: 42,
            }),
        )
        .await
        .unwrap();
    assert!(matches!(
        event,
        NetEvent::ProfileUpdated(profile)
            if profile.user_id == "device" && profile.account_id == "account" && profile.issued_at == 42
    ));

    let event = h
        .respond(
            0,
            server_frame::Body::NodeSettingsUpdatedEvent(v5::NodeSettingsUpdatedEvent {
                display_name: "Node".into(),
                description: "Desc".into(),
            }),
        )
        .await
        .unwrap();
    match event {
        NetEvent::NodeSettingsResult { session_id, result } => {
            assert!(session_id.is_empty());
            assert!(result.request_id.is_empty());
            assert_eq!(result.display_name, "Node");
            assert_eq!(result.description, "Desc");
            assert_eq!(result.error_code, 0);
            assert!(result.error.is_empty());
        }
        other => panic!("unexpected {other:?}"),
    }

    let event = h
        .respond(
            0,
            server_frame::Body::ForumChangedEvent(v5::ForumChangedEvent {
                channel_id: "forum".into(),
                topic: Some(v5::ForumTopic {
                    topic_id: "t".into(),
                    channel_id: "forum".into(),
                    title: "Topic".into(),
                    ..Default::default()
                }),
                post: None,
            }),
        )
        .await
        .unwrap();
    assert!(matches!(
        event,
        NetEvent::ForumChanged(event)
            if event.channel_id == "forum"
                && event
                    .topic
                    .as_ref()
                    .is_some_and(|topic| topic.topic_id == "t")
    ));
}

#[tokio::test]
async fn pushes_never_consume_pending_requests() {
    let mut h = crate::support::Harness::new();
    let frame = h.send(&NetCommand::GuildList).await;
    let ignored = h
        .respond(
            frame.request_id,
            server_frame::Body::ProfileUpdatedEvent(v5::ProfileUpdatedEvent {
                user_id: "device".into(),
                account_id: "account".into(),
                nickname: "Name".into(),
                avatar_url: String::new(),
                issued_at: 1,
            }),
        )
        .await;
    assert!(ignored.is_none());
    let result = h
        .respond(
            frame.request_id,
            server_frame::Body::ListGuildsResult(v5::ListGuildsResult {
                guilds: vec![v5::GuildInfo {
                    id: "g".into(),
                    name: "Guild".into(),
                    owner_id: "owner".into(),
                    member_count: 1,
                    created_at: 0,
                }],
            }),
        )
        .await
        .unwrap();
    assert!(matches!(result, NetEvent::GuildList { guilds } if guilds.len() == 1));
}
