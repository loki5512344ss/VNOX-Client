use vnox_client::proto::types::NetEvent;
use vnox_client::proto::v5::{self, ChannelKind, server_frame};

#[tokio::test]
async fn chat_and_channel_pushes_map_to_existing_events() {
    let mut h = crate::support::Harness::new();
    let message = v5::ChatMessage {
        message_id: "msg-1".into(),
        channel_id: "general".into(),
        sender_id: "alice".into(),
        content: "hello".into(),
        timestamp: 10,
        edited: false,
        reply_to: None,
    };
    let event = h
        .respond(
            0,
            server_frame::Body::ChatMessageEvent(v5::ChatMessageEvent {
                message: Some(message.clone()),
            }),
        )
        .await
        .unwrap();
    assert!(matches!(
        event,
        NetEvent::ChatMessage { message_id, channel_id, sender_id, content, timestamp, .. }
            if message_id == "msg-1"
                && channel_id == "general"
                && sender_id == "alice"
                && content == "hello"
                && timestamp == 10
    ));

    let event = h
        .respond(
            0,
            server_frame::Body::ChatHistoryEvent(v5::ChatHistoryEvent {
                channel_id: "general".into(),
                messages: vec![message],
            }),
        )
        .await
        .unwrap();
    assert!(matches!(
        event,
        NetEvent::ChatHistory { channel_id, messages }
            if channel_id == "general" && messages.len() == 1 && messages[0].message_id == "msg-1"
    ));

    let event = h
        .respond(
            0,
            server_frame::Body::UserJoinEvent(v5::UserJoinEvent {
                channel_id: "general".into(),
                user_id: "alice".into(),
                nickname: "Alice".into(),
                account_id: "acct-a".into(),
                avatar_url: "/avatar".into(),
            }),
        )
        .await
        .unwrap();
    assert!(matches!(
        event,
        NetEvent::UserJoin { channel_id, user_id, nickname, account_id, avatar_url }
            if channel_id == "general"
                && user_id == "alice"
                && nickname == "Alice"
                && account_id == "acct-a"
                && avatar_url == "/avatar"
    ));

    let event = h
        .respond(
            0,
            server_frame::Body::UserLeaveEvent(v5::UserLeaveEvent {
                channel_id: "general".into(),
                user_id: "alice".into(),
            }),
        )
        .await
        .unwrap();
    assert!(matches!(
        event,
        NetEvent::UserLeave { channel_id, user_id }
            if channel_id == "general" && user_id == "alice"
    ));

    let event = h
        .respond(
            0,
            server_frame::Body::ChannelCreatedEvent(v5::ChannelCreatedEvent {
                channel_id: "new".into(),
                channel_name: "New".into(),
                kind: ChannelKind::Voice as i32,
                guild_id: Some("guild-1".into()),
                parent_id: Some("cat".into()),
                position: 3,
            }),
        )
        .await
        .unwrap();
    assert!(matches!(
        event,
        NetEvent::ChannelCreated { channel_id, channel_name, kind, guild_id, parent_id, position }
            if channel_id == "new"
                && channel_name == "New"
                && kind == "voice"
                && guild_id.as_deref() == Some("guild-1")
                && parent_id.as_deref() == Some("cat")
                && position == 3
    ));

    let event = h
        .respond(
            0,
            server_frame::Body::ChannelEditedEvent(v5::ChannelEditedEvent {
                channel_id: "new".into(),
                channel_name: "Renamed".into(),
                parent_id: Some(String::new()),
                position: Some(5),
            }),
        )
        .await
        .unwrap();
    assert!(matches!(
        event,
        NetEvent::ChannelEdited { channel_id, channel_name, parent_id, position }
            if channel_id == "new"
                && channel_name == "Renamed"
                && parent_id.as_deref() == Some("")
                && position == Some(5)
    ));

    let event = h
        .respond(
            0,
            server_frame::Body::ChannelDeletedEvent(v5::ChannelDeletedEvent {
                channel_id: "new".into(),
            }),
        )
        .await
        .unwrap();
    assert!(matches!(event, NetEvent::ChannelDeleted { channel_id } if channel_id == "new"));

    let event = h
        .respond(
            0,
            server_frame::Body::ReactionAddedEvent(v5::ReactionAddedEvent {
                message_id: "msg-1".into(),
                channel_id: "general".into(),
                emoji: "+1".into(),
                user_id: "alice".into(),
            }),
        )
        .await
        .unwrap();
    assert!(matches!(
        event,
        NetEvent::ReactionAdded { channel_id, message_id, user_id, emoji }
            if channel_id == "general"
                && message_id == "msg-1"
                && user_id == "alice"
                && emoji == "+1"
    ));
}
