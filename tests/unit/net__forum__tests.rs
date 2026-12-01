use super::{NetEvent, PID_FORUM_REQUEST, framing, is_mutation, mpsc, unsupported, wire, write};

#[tokio::test]
async fn unsupported_server_returns_correlated_forum_error_without_join_error() {
    let (tx, mut rx) = mpsc::channel(1);
    let request = wire::ForumRequest {
        request_id: "request".into(),
        channel_id: "forum".into(),
        topic_id: "topic".into(),
        operation: wire::ForumOperation::Open as i32,
        ..Default::default()
    };
    unsupported(&request, &tx).await;
    let NetEvent::ForumResult(result) = rx.recv().await.unwrap() else {
        panic!("forum errors must stay separate from join errors")
    };
    assert_eq!(result.request_id, "request");
    assert_eq!(result.channel_id, "forum");
    assert_eq!(result.topic_id, "topic");
    assert_ne!(result.error_code, 0);
}
#[tokio::test]
async fn request_wire_keeps_topic_message_and_pagination_fields() {
    let request = wire::ForumRequest {
        request_id: "request".into(),
        operation: wire::ForumOperation::Create as i32,
        channel_id: "forum".into(),
        topic_id: "topic".into(),
        message_id: "message".into(),
        title: "Title".into(),
        content: "First post".into(),
        offset: 12,
        limit: 20,
    };
    let (mut sender, mut receiver) = tokio::io::duplex(4096);
    write(&mut sender, &mut 0, &request).await.unwrap();
    let packet = framing::read(&mut receiver).await.unwrap();
    assert_eq!(packet.packet_id, PID_FORUM_REQUEST);
    let decoded: wire::ForumRequest = wire::decode(&packet.payload).unwrap();
    assert_eq!(decoded, request);
    assert!(is_mutation(&decoded));
}
