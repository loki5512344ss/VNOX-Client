use vnox_client::proto::types::{NetCommand, NetEvent};
use vnox_client::proto::v5::{self, ChannelKind, ErrorCode, server_frame};

fn state() -> vnox_client::proto::v5::ChannelState {
    vnox_client::proto::v5::ChannelState {
        channel_id: "general".into(),
        channel_name: "General".into(),
        kind: ChannelKind::Text as i32,
        members: vec![v5::MemberInfo {
            user_id: "alice".into(),
            nickname: "Alice".into(),
            in_voice: false,
            account_id: "acct-a".into(),
            avatar_url: "/avatar".into(),
        }],
        voice_endpoint: "127.0.0.1:7000".into(),
        guild_id: Some("guild-1".into()),
        parent_id: Some("cat-1".into()),
        position: 1,
    }
}

#[tokio::test]
async fn channel_results_map_to_existing_state_and_list_events() {
    let mut h = crate::support::Harness::new();
    let frame = h
        .send(&NetCommand::JoinChannel {
            channel_id: "general".into(),
        })
        .await;
    let event = h
        .respond(
            frame.request_id,
            server_frame::Body::JoinChannelResult(v5::JoinChannelResult {
                channel: Some(state()),
            }),
        )
        .await
        .unwrap();
    match event {
        NetEvent::ChannelState {
            channel_id,
            channel_name,
            kind,
            members,
            voice_endpoint,
            guild_id,
            parent_id,
            position,
        } => {
            assert_eq!(channel_id, "general");
            assert_eq!(channel_name, "General");
            assert_eq!(kind, "text");
            assert_eq!(voice_endpoint, "127.0.0.1:7000");
            assert_eq!(guild_id.as_deref(), Some("guild-1"));
            assert_eq!(parent_id.as_deref(), Some("cat-1"));
            assert_eq!(position, 1);
            assert_eq!(members.len(), 1);
            assert_eq!(members[0].user_id, "alice");
            assert_eq!(members[0].account_id, "acct-a");
            assert_eq!(members[0].avatar_url, "/avatar");
        }
        other => panic!("unexpected {other:?}"),
    }

    let frame = h
        .send(&NetCommand::ChannelCreate {
            channel_id: "new".into(),
            channel_name: "New".into(),
            kind: "text".into(),
            guild_id: None,
            parent_id: None,
            position: 0,
        })
        .await;
    let event = h
        .respond(
            frame.request_id,
            server_frame::Body::CreateChannelResult(v5::CreateChannelResult {
                channel: Some(v5::ChannelState {
                    channel_id: "new".into(),
                    channel_name: "New".into(),
                    kind: ChannelKind::Text as i32,
                    ..Default::default()
                }),
            }),
        )
        .await
        .unwrap();
    assert!(
        matches!(event, NetEvent::ChannelState { channel_id, kind, .. } if channel_id == "new" && kind == "text")
    );

    let frame = h.send(&NetCommand::ChannelList).await;
    let event = h
        .respond(
            frame.request_id,
            server_frame::Body::ListChannelsResult(v5::ListChannelsResult {
                channels: vec![
                    v5::ChannelListItem {
                        channel_id: "general".into(),
                        channel_name: "General".into(),
                        kind: ChannelKind::Text as i32,
                        guild_id: None,
                        parent_id: None,
                        position: 0,
                    },
                    v5::ChannelListItem {
                        channel_id: "voice".into(),
                        channel_name: "Voice".into(),
                        kind: ChannelKind::Voice as i32,
                        guild_id: Some("guild-1".into()),
                        parent_id: Some("cat".into()),
                        position: 2,
                    },
                ],
                guild_id: None,
            }),
        )
        .await
        .unwrap();
    match event {
        NetEvent::ChannelListEvent { channels } => {
            assert_eq!(channels.len(), 2);
            assert_eq!(channels[0].kind, "text");
            assert_eq!(channels[1].kind, "voice");
            assert_eq!(channels[1].guild_id.as_deref(), Some("guild-1"));
            assert_eq!(channels[1].parent_id.as_deref(), Some("cat"));
            assert_eq!(channels[1].position, 2);
        }
        other => panic!("unexpected {other:?}"),
    }

    for (command, result) in [
        (
            NetCommand::LeaveChannel {
                channel_id: "general".into(),
            },
            server_frame::Body::LeaveChannelResult(v5::LeaveChannelResult {}),
        ),
        (
            NetCommand::ChannelDelete {
                channel_id: "general".into(),
            },
            server_frame::Body::DeleteChannelResult(v5::DeleteChannelResult {}),
        ),
        (
            NetCommand::ChannelEdit {
                channel_id: "general".into(),
                channel_name: "Renamed".into(),
                parent_id: None,
                position: None,
            },
            server_frame::Body::EditChannelResult(v5::EditChannelResult {}),
        ),
    ] {
        let frame = h.send(&command).await;
        assert!(h.respond(frame.request_id, result).await.is_none());
    }
}

#[tokio::test]
async fn chat_mutation_results_are_empty_acks_and_errors_clear_pending() {
    let mut h = crate::support::Harness::new();
    let message = v5::ChatMessage {
        message_id: "msg-1".into(),
        channel_id: "general".into(),
        sender_id: "alice".into(),
        content: "hello".into(),
        timestamp: 10,
        edited: false,
        reply_to: Some("parent".into()),
    };
    let frame = h
        .send(&NetCommand::SendChat {
            channel_id: "general".into(),
            content: "hello".into(),
            reply_to: Some("parent".into()),
        })
        .await;
    let event = h
        .respond(
            frame.request_id,
            server_frame::Body::SendChatMessageResult(v5::SendChatMessageResult {
                message: Some(message),
            }),
        )
        .await
        .unwrap();
    assert!(matches!(
        event,
        NetEvent::ChatMessage {
            message_id,
            channel_id,
            sender_id,
            nickname,
            content,
            timestamp,
            reply_to
        } if message_id == "msg-1"
            && channel_id == "general"
            && sender_id == "alice"
            && nickname == "alice"
            && content == "hello"
            && timestamp == 10
            && reply_to.as_deref() == Some("parent")
    ));

    for (command, result) in [
        (
            NetCommand::ReactionAdd {
                channel_id: "general".into(),
                message_id: "msg-1".into(),
                emoji: "+1".into(),
            },
            server_frame::Body::AddReactionResult(v5::AddReactionResult {}),
        ),
        (
            NetCommand::ReactionRemove {
                channel_id: "general".into(),
                message_id: "msg-1".into(),
                emoji: "+1".into(),
            },
            server_frame::Body::RemoveReactionResult(v5::RemoveReactionResult {}),
        ),
        (
            NetCommand::MessageEdit {
                channel_id: "general".into(),
                message_id: "msg-1".into(),
                content: "edited".into(),
            },
            server_frame::Body::EditMessageResult(v5::EditMessageResult {}),
        ),
        (
            NetCommand::MessageDelete {
                channel_id: "general".into(),
                message_id: "msg-1".into(),
            },
            server_frame::Body::DeleteMessageResult(v5::DeleteMessageResult {}),
        ),
        (
            NetCommand::TypingStart {
                channel_id: "general".into(),
            },
            server_frame::Body::StartTypingResult(v5::StartTypingResult {}),
        ),
        (
            NetCommand::ReadReceipt {
                channel_id: "general".into(),
                last_read_message_id: "msg-1".into(),
            },
            server_frame::Body::UpdateReadReceiptResult(v5::UpdateReadReceiptResult {}),
        ),
    ] {
        let frame = h.send(&command).await;
        assert!(h.respond(frame.request_id, result).await.is_none());
    }

    let frame = h
        .send(&NetCommand::ChannelDelete {
            channel_id: "missing".into(),
        })
        .await;
    let event = h
        .respond_error(frame.request_id, ErrorCode::Forbidden, "not allowed")
        .await
        .unwrap();
    assert!(matches!(
        event,
        NetEvent::Error { code, message }
            if code == ErrorCode::Forbidden as u32 && message == "not allowed"
    ));
    assert!(
        h.respond(
            frame.request_id,
            server_frame::Body::DeleteChannelResult(v5::DeleteChannelResult {})
        )
        .await
        .is_none()
    );
}
