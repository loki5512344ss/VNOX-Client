//! Client-internal encrypted-message progress; these types are never serialized on the wire.

/// Reason an individual encrypted message could not proceed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OlmSendFailure {
    NoDevices,
    TooManyDevices,
    TooLarge,
    QueueFull,
    NotReady,
    Timeout,
    IdentityChanged,
    SessionChanged,
    InvalidRecipient,
    StorageUnavailable,
    GatewayRejected,
}

impl std::fmt::Display for OlmSendFailure {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "{self:?}")
    }
}

impl std::error::Error for OlmSendFailure {}

/// Gateway acceptance is distinct from local encrypted history preparation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OlmDeliveryState {
    Queued,
    Retrying,
    Sent,
}
