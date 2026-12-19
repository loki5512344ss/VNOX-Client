//! Client-facing content model types decoupled from wire envelopes.
use crate::proto::v5;

pub use v5::{
    AuditLogEntry, ForumAuthor, ForumChangedEvent as ForumChanged, ForumOperation, ForumPost,
    ForumTopic, GuildMemberInfo, InviteInfo, ProfileUpdatedEvent as ProfileUpdated, RoleInfo,
};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ForumRequest {
    pub request_id: String,
    pub operation: i32,
    pub channel_id: String,
    pub topic_id: String,
    pub title: String,
    pub content: String,
    pub offset: u32,
    pub limit: u32,
    pub message_id: String,
}

#[derive(Debug, Clone, Default)]
pub struct ForumResult {
    pub request_id: String,
    pub operation: i32,
    pub channel_id: String,
    pub topic_id: String,
    pub topics: Vec<v5::ForumTopic>,
    pub posts: Vec<v5::ForumPost>,
    pub has_more: bool,
    pub error_code: u32,
    pub error: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AttachmentResult {
    pub request_id: String,
    pub channel_id: String,
    pub attachment_id: String,
    pub mime: String,
    pub data: Vec<u8>,
    pub error: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WebhookRequest {
    pub id: String,
    pub channel_id: String,
    pub name: String,
    pub direction: String,
    pub provider: String,
    pub endpoint: String,
    pub request_id: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WebhookInfo {
    pub id: String,
    pub channel_id: String,
    pub name: String,
    pub direction: String,
    pub provider: String,
    pub endpoint: String,
    pub created_at: i64,
    pub revoked: bool,
    pub suspended_reason: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WebhookListResult {
    pub hooks: Vec<WebhookInfo>,
    pub request_id: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WebhookErrorResult {
    pub request_id: String,
    pub code: u32,
    pub message: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MediaControl {
    pub action: u32,
    pub channel_id: String,
    pub share_id: String,
    pub target_session_id: String,
    pub body: String,
    pub mline_index: u32,
    pub application_audio: bool,
    pub microphone: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MediaEvent {
    pub action: u32,
    pub channel_id: String,
    pub share_id: String,
    pub target_session_id: String,
    pub body: String,
    pub mline_index: u32,
    pub application_audio: bool,
    pub microphone: bool,
    pub sender_session_id: String,
    pub publisher_user_id: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NodeSettingsRequest {
    pub request_id: String,
    pub update: bool,
    pub display_name: String,
    pub description: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NodeSettingsResult {
    pub request_id: String,
    pub display_name: String,
    pub description: String,
    pub error_code: u32,
    pub error: String,
}
