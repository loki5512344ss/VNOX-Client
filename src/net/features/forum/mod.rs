//! Capability-gated forum packets. Errors retain request correlation and never cancel voice joins.
use crate::proto::{framing, payloads::PID_FORUM_REQUEST, types::NetEvent, wire};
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
    include!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/unit/net__forum__tests.rs"
    ));
}
