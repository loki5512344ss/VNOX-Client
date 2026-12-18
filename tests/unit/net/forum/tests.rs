use super::{ForumOperation, ForumRequest, ForumResult, NetEvent, is_mutation, mpsc, unsupported};

#[tokio::test]
async fn unsupported_server_returns_correlated_forum_error_without_join_error() {
    let (tx, mut rx) = mpsc::channel(1);
    let request = ForumRequest {
        request_id: "request".into(),
        channel_id: "forum".into(),
        topic_id: "topic".into(),
        operation: ForumOperation::Open as i32,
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
#[test]
fn request_model_keeps_topic_message_and_pagination_fields() {
    let request = ForumRequest {
        request_id: "request".into(),
        operation: ForumOperation::Create as i32,
        channel_id: "forum".into(),
        topic_id: "topic".into(),
        message_id: "message".into(),
        title: "Title".into(),
        content: "First post".into(),
        offset: 12,
        limit: 20,
    };
    assert!(is_mutation(&request));
    assert!(!is_mutation(&ForumRequest {
        operation: ForumOperation::List as i32,
        ..Default::default()
    }));
    let _ = ForumResult::default();
}
