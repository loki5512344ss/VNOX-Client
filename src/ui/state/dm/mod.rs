//! Local delivery state; the wire message format remains unchanged.

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DmDelivery {
    Sending,
    Sent,
    Failed(String),
}

#[derive(Debug, Clone)]
pub struct PendingDm {
    pub conversation_id: String,
    pub content: String,
    pub timestamp: i64,
    pub state: DmDelivery,
    /// None after a disconnect; re-submit only once the replacement Olm session is ready.
    pub session_id: Option<String>,
}
