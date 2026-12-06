/// A new connection gets a fresh generation, even when reconnecting to the same server.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Scope {
    pub connection: u64,
    pub channel_id: String,
    pub channel_name: String,
    pub guild_id: String,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Incoming,
    GitHub,
    Outgoing,
}
impl Kind {
    pub fn from_index(index: i32) -> Option<Self> {
        match index {
            0 => Some(Self::Incoming),
            1 => Some(Self::GitHub),
            2 => Some(Self::Outgoing),
            _ => None,
        }
    }
}
pub struct Form {
    pub name: String,
    pub kind: Kind,
    pub endpoint: String,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    Disconnected,
    InvalidChannel,
    Busy,
    PermissionDenied,
    InvalidName,
    InvalidEndpoint,
    MissingHook,
    RequestFailed,
    RateLimited,
    TimedOut,
    InvalidResponse,
    SecretVisible,
}
impl Error {
    pub fn message(self) -> &'static str {
        match self {
            Self::Disconnected => "Connect to a server before managing webhooks.",
            Self::InvalidChannel => "Choose a server text channel before managing webhooks.",
            Self::Busy => "Wait for the current webhook request to finish.",
            Self::PermissionDenied => {
                "Only the server owner or members with Manage Webhooks can change integrations."
            }
            Self::InvalidName => "Use a webhook name between 1 and 64 characters.",
            Self::InvalidEndpoint => {
                "Enter an HTTPS destination without credentials, query parameters or a fragment."
            }
            Self::MissingHook => "This webhook is no longer available. Refresh the list.",
            Self::RequestFailed => {
                "The server could not complete this webhook request. Refresh before trying again."
            }
            Self::RateLimited => {
                "Too many webhook requests, or this channel has reached its integration limit."
            }
            Self::TimedOut => {
                "The request timed out. Its result is unknown; refresh before making another change."
            }
            Self::InvalidResponse => {
                "The server returned an invalid webhook response. Refresh before trying again."
            }
            Self::SecretVisible => "Copy or hide the current secret before making another change.",
        }
    }
}
