//! Capability-gated forum packets. Errors retain request correlation and never cancel voice joins.
use super::{framing, payloads::PID_FORUM_REQUEST, types::NetEvent, wire};
use tokio::io::AsyncWrite;
use tokio::sync::mpsc;

pub fn is_mutation(request: &wire::ForumRequest) -> bool {
    matches!(
        wire::ForumOperation::try_from(request.operation),
        Ok(wire::ForumOperation::Create | wire::ForumOperation::Reply)
    )
}

pub async fn unsupported(request: &wire::ForumRequest, events: &mpsc::Sender<NetEvent>) {
    error(request, "This server does not support forums yet.", events).await;
}
pub async fn error(request: &wire::ForumRequest, message: &str, events: &mpsc::Sender<NetEvent>) {
    let _ = events
        .send(NetEvent::ForumResult(Box::new(wire::ForumResult {
            request_id: request.request_id.clone(),
            operation: request.operation,
            channel_id: request.channel_id.clone(),
            topic_id: request.topic_id.clone(),
            error_code: u32::MAX,
            error: message.into(),
            ..Default::default()
        })))
        .await;
}

pub async fn write(
    stream: &mut (impl AsyncWrite + Unpin),
    seq: &mut u32,
    request: &wire::ForumRequest,
) -> anyhow::Result<()> {
    framing::write(stream, PID_FORUM_REQUEST, seq, &wire::encode(request)?).await
}

#[cfg(test)]
mod tests {
    use super::*;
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
}
