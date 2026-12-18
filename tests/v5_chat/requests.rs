use vnox_client::proto::types::NetCommand;
use vnox_client::proto::v5::{self, ChannelKind, client_frame::Body as Out};

#[tokio::test]
async fn chat_and_channel_requests_use_typed_v5_bodies_with_unique_ids() {
    let mut h = crate::support::Harness::new();
    let cases = [
        (
            NetCommand::JoinChannel {
                channel_id: "voice".into(),
            },
            Out::JoinChannel(v5::JoinChannel {
                channel_id: "voice".into(),
            }),
        ),
        (
            NetCommand::LeaveChannel {
                channel_id: "general".into(),
            },
            Out::LeaveChannel(v5::LeaveChannel {
                channel_id: "general".into(),
            }),
        ),
        (
            NetCommand::ChannelCreate {
                channel_id: "new-room".into(),
                channel_name: "New Room".into(),
                kind: "voice".into(),
                guild_id: Some("guild-1".into()),
                parent_id: Some("cat-1".into()),
                position: 4,
            },
            Out::CreateChannel(v5::CreateChannel {
                channel_id: "new-room".into(),
                channel_name: "New Room".into(),
                kind: ChannelKind::Voice as i32,
                guild_id: Some("guild-1".into()),
                parent_id: Some("cat-1".into()),
                position: 4,
            }),
        ),
        (
            NetCommand::ChannelEdit {
                channel_id: "new-room".into(),
                channel_name: "Renamed".into(),
                parent_id: Some(String::new()),
                position: Some(2),
            },
            Out::EditChannel(v5::EditChannel {
                channel_id: "new-room".into(),
                channel_name: "Renamed".into(),
                parent_id: Some(String::new()),
                position: Some(2),
            }),
        ),
        (
            NetCommand::ChannelDelete {
                channel_id: "new-room".into(),
            },
            Out::DeleteChannel(v5::DeleteChannel {
                channel_id: "new-room".into(),
            }),
        ),
        (
            NetCommand::ChannelList,
            Out::ListChannels(v5::ListChannels { guild_id: None }),
        ),
        (
            NetCommand::ReactionAdd {
                channel_id: "general".into(),
                message_id: "msg-1".into(),
                emoji: "+1".into(),
            },
            Out::AddReaction(v5::AddReaction {
                message_id: "msg-1".into(),
                channel_id: "general".into(),
                emoji: "+1".into(),
            }),
        ),
        (
            NetCommand::ReactionRemove {
                channel_id: "general".into(),
                message_id: "msg-1".into(),
                emoji: "+1".into(),
            },
            Out::RemoveReaction(v5::RemoveReaction {
                message_id: "msg-1".into(),
                channel_id: "general".into(),
                emoji: "+1".into(),
            }),
        ),
        (
            NetCommand::MessageEdit {
                channel_id: "general".into(),
                message_id: "msg-1".into(),
                content: "edited".into(),
            },
            Out::EditMessage(v5::EditMessage {
                message_id: "msg-1".into(),
                channel_id: "general".into(),
                content: "edited".into(),
            }),
        ),
        (
            NetCommand::MessageDelete {
                channel_id: "general".into(),
                message_id: "msg-1".into(),
            },
            Out::DeleteMessage(v5::DeleteMessage {
                message_id: "msg-1".into(),
                channel_id: "general".into(),
            }),
        ),
        (
            NetCommand::TypingStart {
                channel_id: "general".into(),
            },
            Out::StartTyping(v5::StartTyping {
                channel_id: "general".into(),
            }),
        ),
        (
            NetCommand::ReadReceipt {
                channel_id: "general".into(),
                last_read_message_id: "msg-1".into(),
            },
            Out::UpdateReadReceipt(v5::UpdateReadReceipt {
                channel_id: "general".into(),
                last_read_message_id: "msg-1".into(),
            }),
        ),
    ];
    for (index, (cmd, expected)) in cases.into_iter().enumerate() {
        let frame = h.send(&cmd).await;
        assert_eq!(frame.request_id, index as u64 + 1);
        assert_eq!(frame.body, Some(expected), "command {index} mismatch");
    }

    let frame = h
        .send(&NetCommand::SendChat {
            channel_id: "general".into(),
            content: "hello".into(),
            reply_to: Some("parent".into()),
        })
        .await;
    assert_ne!(frame.request_id, 0);
    let Some(Out::SendChatMessage(message)) = frame.body else {
        panic!("expected SendChatMessage");
    };
    assert!(uuid::Uuid::parse_str(&message.message_id).is_ok());
    assert_eq!(message.channel_id, "general");
    assert_eq!(message.content, "hello");
    assert!(message.timestamp > 0);
    assert_eq!(message.reply_to.as_deref(), Some("parent"));
}
