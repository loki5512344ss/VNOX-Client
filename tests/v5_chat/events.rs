use vnox_client::proto::types::{NetCommand, NetEvent};
use vnox_client::proto::v5::{self, server_frame};

#[tokio::test]
async fn edit_typing_receipt_and_voice_pushes_map_to_existing_events() {
    let mut h = crate::support::Harness::new();
    let event = h
        .respond(
            0,
            server_frame::Body::ReactionRemovedEvent(v5::ReactionRemovedEvent {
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
        NetEvent::ReactionRemoved { channel_id, message_id, user_id, emoji }
            if channel_id == "general" && message_id == "msg-1" && user_id == "alice" && emoji == "+1"
    ));

    let event = h
        .respond(
            0,
            server_frame::Body::MessageEditedEvent(v5::MessageEditedEvent {
                message: Some(v5::ChatMessage {
                    message_id: "msg-1".into(),
                    channel_id: "general".into(),
                    sender_id: "alice".into(),
                    content: "edited".into(),
                    timestamp: 10,
                    edited: true,
                    reply_to: None,
                }),
            }),
        )
        .await
        .unwrap();
    assert!(matches!(
        event,
        NetEvent::MessageEdited { channel_id, message_id, content, edited }
            if channel_id == "general" && message_id == "msg-1" && content == "edited" && edited
    ));

    let event = h
        .respond(
            0,
            server_frame::Body::MessageDeletedEvent(v5::MessageDeletedEvent {
                message_id: "msg-1".into(),
                channel_id: "general".into(),
            }),
        )
        .await
        .unwrap();
    assert!(matches!(
        event,
        NetEvent::MessageDeleted { channel_id, message_id }
            if channel_id == "general" && message_id == "msg-1"
    ));

    let event = h
        .respond(
            0,
            server_frame::Body::TypingEvent(v5::TypingEvent {
                user_id: "alice".into(),
                nickname: "Alice".into(),
                channel_id: "general".into(),
            }),
        )
        .await
        .unwrap();
    assert!(matches!(
        event,
        NetEvent::TypingStart { user_id, nickname, channel_id }
            if user_id == "alice" && nickname == "Alice" && channel_id == "general"
    ));

    let event = h
        .respond(
            0,
            server_frame::Body::ReadReceiptEvent(v5::ReadReceiptEvent {
                channel_id: "general".into(),
                user_id: "alice".into(),
                last_read_message_id: "msg-1".into(),
            }),
        )
        .await
        .unwrap();
    assert!(matches!(
        event,
        NetEvent::ReadReceiptBroadcast { channel_id, user_id, last_read_message_id }
            if channel_id == "general" && user_id == "alice" && last_read_message_id == "msg-1"
    ));
}

#[tokio::test]
async fn send_chat_result_and_push_deduplicate_by_message_id() {
    let mut h = crate::support::Harness::new();
    let frame = h
        .send(&NetCommand::SendChat {
            channel_id: "general".into(),
            content: "hello".into(),
            reply_to: None,
        })
        .await;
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
            frame.request_id,
            server_frame::Body::SendChatMessageResult(v5::SendChatMessageResult {
                message: Some(message.clone()),
            }),
        )
        .await
        .unwrap();
    assert!(matches!(event, NetEvent::ChatMessage { message_id, .. } if message_id == "msg-1"));
    assert!(
        h.respond(
            0,
            server_frame::Body::ChatMessageEvent(v5::ChatMessageEvent {
                message: Some(message),
            })
        )
        .await
        .is_none()
    );

    let frame = h.send(&NetCommand::FriendList).await;
    let wrong_id = h
        .respond(
            frame.request_id,
            server_frame::Body::TypingEvent(v5::TypingEvent {
                user_id: "alice".into(),
                nickname: "Alice".into(),
                channel_id: "general".into(),
            }),
        )
        .await;
    assert!(wrong_id.is_none());
    assert!(
        h.respond(
            frame.request_id,
            server_frame::Body::ListFriendsResult(v5::ListFriendsResult { friends: vec![] })
        )
        .await
        .is_some()
    );
}
