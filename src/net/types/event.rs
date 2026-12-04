use super::info::{ChannelListItem, ChatMsg, FriendInfo, GuildInfo, MemberInfo, PresenceInfo};
use std::net::SocketAddr;

#[derive(Debug, Clone)]
pub enum NetEvent {
    OlmSendRejected {
        session_id: String,
        message_id: String,
    },
    OlmReady {
        session_id: String,
        account_id: String,
    },
    OlmUnavailable {
        session_id: String,
    },
    OlmMessage {
        session_id: String,
        message: crate::e2ee::OlmMessage,
    },
    OlmWarning {
        session_id: String,
        message: String,
    },
    DeviceResult(crate::net::wire::DeviceResult),
    ToDeviceResult(crate::net::wire::ToDeviceResult),
    OpaqueBlobResult(crate::net::wire::OpaqueBlobResult),
    ForumResult(Box<crate::net::wire::ForumResult>),
    ForumChanged(Box<crate::net::wire::ForumChanged>),
    /// A local profile refresh/activity warning; it is not a gateway join refusal.
    ProfileWarning {
        message: String,
        rejected_join: Option<String>,
    },
    ProfileUpdated(crate::net::wire::ProfileUpdated),
    /// Central enrollment must be approved again; retries cannot repair it.
    AccountRequired,
    AttachmentResult(crate::net::wire::AttachmentResult),
    VoiceRevoked {
        channel_id: String,
    },
    MediaEvent(crate::net::wire::MediaEvent),
    WebhookResult(WebhookManagementResult),
    WebhookList(crate::net::wire::WebhookListResult),
    WebhookError(crate::net::wire::WebhookErrorResult),
    NodeSettingsResult {
        session_id: String,
        result: crate::net::wire::NodeSettingsResult,
    },
    Connected {
        /// Canonical trust key of the transport that completed this handshake.
        gateway: String,
        session_id: String,
        node_name: String,
        restored: bool,
        private_mode: bool,
        node_admin: bool,
        node_settings: bool,
        channel_structure: bool,
        forums: bool,
        lnex_phase1: bool,
    },
    Disconnected {
        reason: String,
        will_retry: bool,
    },
    /// The user has to decide about a server certificate (first use or changed fingerprint).
    TrustProblem(crate::net::trust::TrustProblem),
    Reconnecting {
        attempt: u32,
        delay_secs: u64,
    },
    ChannelState {
        channel_id: String,
        channel_name: String,
        kind: String,
        members: Vec<MemberInfo>,
        voice_endpoint: String,
        guild_id: Option<String>,
        parent_id: Option<String>,
        position: i32,
    },
    ChannelCreated {
        channel_id: String,
        channel_name: String,
        kind: String,
        guild_id: Option<String>,
        parent_id: Option<String>,
        position: i32,
    },
    ChannelEdited {
        channel_id: String,
        channel_name: String,
        parent_id: Option<String>,
        position: Option<i32>,
    },
    ChannelDeleted {
        channel_id: String,
    },
    ChannelListEvent {
        channels: Vec<ChannelListItem>,
    },
    ChatMessage {
        message_id: String,
        channel_id: String,
        sender_id: String,
        nickname: String,
        content: String,
        timestamp: i64,
        /// Optional message_id this message is replying to.
        reply_to: Option<String>,
    },
    ChatHistory {
        channel_id: String,
        messages: Vec<ChatMsg>,
    },
    UserJoin {
        account_id: String,
        avatar_url: String,
        channel_id: String,
        user_id: String,
        nickname: String,
    },
    UserLeave {
        channel_id: String,
        user_id: String,
    },
    VoicePacket {
        channel_id: u64,
        voice_seq: u32,
        timestamp: u32,
        sender: SocketAddr,
        /// Hex-encoded Ed25519 public key of the sender (Phase 1.3 attribution).
        /// Empty for legacy packets that didn't include sender_id.
        sender_id: String,
        opus_data: Vec<u8>,
    },
    Error {
        code: u32,
        message: String,
    },
    LatencyUpdate {
        rtt_ms: u32,
    },
    DmStart {
        dm_id: String,
        other_user_id: String,
        other_account_id: String,
        other_nickname: String,
        messages: Vec<ChatMsg>,
        unread_count: u32,
    },
    DmMessage {
        dm_id: String,
        sender_id: String,
        content: String,
        timestamp: i64,
    },
    DmHistory {
        dm_id: String,
        messages: Vec<ChatMsg>,
    },
    TypingStart {
        user_id: String,
        nickname: String,
        channel_id: String,
    },
    ReadReceiptBroadcast {
        channel_id: String,
        user_id: String,
        last_read_message_id: String,
    },
    GuildList {
        guilds: Vec<GuildInfo>,
    },
    GuildCreated {
        guild_id: String,
        name: String,
        owner_id: String,
    },
    GuildDeleted {
        guild_id: String,
    },
    GuildMemberJoined {
        guild_id: String,
        user_id: String,
        nickname: String,
    },
    GuildMemberLeft {
        guild_id: String,
        user_id: String,
    },
    GuildMemberKicked {
        guild_id: String,
        user_id: String,
    },
    InviteCreated {
        id: String,
        guild_id: String,
        guild_name: String,
        code: String,
        creator_id: String,
        max_uses: Option<i64>,
        uses: i64,
        expires_at: Option<i64>,
        created_at: i64,
    },
    InviteAccepted {
        guild_id: String,
        guild_name: String,
    },
    InviteDeleted {
        guild_id: String,
        invite_id: String,
    },
    RoleCreated {
        role_id: String,
        guild_id: String,
        name: String,
    },
    RoleDeleted {
        role_id: String,
        guild_id: String,
    },
    GuildAuditLog {
        guild_id: String,
        entries: Vec<crate::net::payloads::AuditLogEntryPayload>,
    },
    GuildMemberList {
        guild_id: String,
        members: Vec<crate::net::payloads::GuildMemberInfoPayload>,
    },
    GuildRoleList {
        guild_id: String,
        roles: Vec<crate::net::payloads::GuildRoleInfoPayload>,
    },
    UserColor {
        user_id: String,
        color: String,
    },
    PresenceSync {
        presences: Vec<PresenceInfo>,
    },
    PresenceUpdated {
        user_id: String,
        status: String,
        custom_status: Option<String>,
        activity: Option<String>,
    },
    FriendList {
        friends: Vec<FriendInfo>,
    },
    FriendRequested {
        user_id: String,
        nickname: String,
    },
    FriendAccepted {
        user_id: String,
        nickname: String,
    },
    FriendRemoved {
        user_id: String,
    },
    BlockList {
        blocked: Vec<String>,
    },
    BlockedUser {
        user_id: String,
    },
    UnblockedUser {
        user_id: String,
    },
    ReactionAdded {
        channel_id: String,
        message_id: String,
        user_id: String,
        emoji: String,
    },
    ReactionRemoved {
        channel_id: String,
        message_id: String,
        user_id: String,
        emoji: String,
    },
    MessageEdited {
        channel_id: String,
        message_id: String,
        content: String,
        edited: bool,
    },
    MessageDeleted {
        channel_id: String,
        message_id: String,
    },
    E2eeDmKeyExchange {
        dm_id: String,
        e2ee_public_key: Vec<u8>,
    },
    E2eeDmKeyExchangeAck {
        dm_id: String,
    },
    E2eeDmMessage {
        dm_id: String,
        sender_id: String,
        ciphertext: Vec<u8>,
        timestamp: i64,
    },
    E2eeDmHistory {
        dm_id: String,
        messages: Vec<crate::net::payloads::E2eeDmMessagePayload>,
    },
}

/// One-time management secret. Debug deliberately omits it.
#[derive(Clone)]
pub struct WebhookManagementResult {
    pub request_id: String,
    pub hook: Option<crate::net::wire::WebhookInfo>,
    pub secret: String,
}
impl std::fmt::Debug for WebhookManagementResult {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("WebhookManagementResult")
            .field("hook", &self.hook)
            .field("secret", &"[REDACTED]")
            .finish()
    }
}
