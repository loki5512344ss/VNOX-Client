//! Capability-gated forum requests. Errors retain request correlation and never cancel voice joins.
use crate::proto::{
    types::{ForumRequest, ForumResult, NetEvent},
    v5::ForumOperation,
};
use tokio::sync::mpsc;

pub fn is_mutation(request: &ForumRequest) -> bool {
    matches!(
        ForumOperation::try_from(request.operation),
        Ok(ForumOperation::Create | ForumOperation::Reply)
    )
}

pub async fn unsupported(request: &ForumRequest, events: &mpsc::Sender<NetEvent>) {
    error(request, "This server does not support forums yet.", events).await;
}
pub async fn error(request: &ForumRequest, message: &str, events: &mpsc::Sender<NetEvent>) {
    let _ = events
        .send(NetEvent::ForumResult(Box::new(ForumResult {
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

#[cfg(test)]
#[path = "../../../../tests/unit/net/forum/tests.rs"]
mod tests;
