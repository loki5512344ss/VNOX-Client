#[derive(Debug)]
pub enum NetCommand {
    /// Explicitly accept exactly the observed replacement, fenced with ForSession.
    OlmTrustDevice {
        expected: crate::proto::devices::PublicDevice,
        replacement: crate::proto::devices::PublicDevice,
    },
    OlmSend {
        recipient_account_id: String,
        message_id: String,
        content: String,
        timestamp: i64,
    },
    DeviceRequest(crate::proto::devices::DeviceRequest),
    ToDeviceRequest(crate::proto::devices::ToDeviceRequest),
    OpaqueBlobRequest(crate::proto::devices::OpaqueBlobRequest),
    GetMediaSession {
        channel_id: String,
    },
    ForumRequest(crate::proto::wire::ForumRequest),
    /// Fence an administrative channel mutation to the authenticated session that prepared it.
    ForSession {
        session_id: String,
        command: Box<NetCommand>,
    },
    AttachmentUpload {
        request_id: String,
        channel_id: String,
        data: Vec<u8>,
    },
    AttachmentFetch {
        request_id: String,
        channel_id: String,
        attachment_id: String,
    },
    MediaControl(crate::proto::wire::MediaControl),
    Webhook {
        operation: WebhookOperation,
        request: crate::proto::wire::WebhookRequest,
    },
    Connect {
        address: String,
        auto_reconnect: bool,
    },
    /// Connect using a Central account proof obtained from an embedded invite bind.
    ConnectWithProof {
        address: String,
        auto_reconnect: bool,
        admission_proof: Vec<u8>,
    },
    /// Pre-auth invite bind against an embedded Central node (before HELLO/AUTH).
    InviteBind {
        address: String,
        code: String,
    },
    JoinChannel {
        channel_id: String,
    },
    LeaveChannel {
        channel_id: String,
    },
    NodeSettingsRequest(crate::proto::wire::NodeSettingsRequest),
    ChannelCreate {
        channel_id: String,
        channel_name: String,
        kind: String,
        guild_id: Option<String>,
        parent_id: Option<String>,
        position: i32,
    },
    ChannelEdit {
        channel_id: String,
        channel_name: String,
        parent_id: Option<String>,
        position: Option<i32>,
    },
    ChannelDelete {
        channel_id: String,
    },
    ChannelList,
    SendChat {
        channel_id: String,
        content: String,
        /// Optional message_id this message is replying to.
        reply_to: Option<String>,
    },
    SendVoice {
        channel_id: u64,
        voice_seq: u32,
        timestamp: u32,
        opus_data: Vec<u8>,
    },
    DmStart {
        target_user_id: String,
    },
    DmSend {
        dm_id: String,
        content: String,
    },
    DmReadAck {
        dm_id: String,
    },
    DmSearch {
        dm_id: String,
        query: String,
    },
    GuildCreate {
        name: String,
    },
    GuildDelete {
        guild_id: String,
    },
    GuildList,
    GuildJoin {
        guild_id: String,
        invite_code: Option<String>,
    },
    GuildLeave {
        guild_id: String,
    },
    InviteCreate {
        guild_id: String,
        max_uses: Option<i64>,
        expires_in_seconds: Option<i64>,
    },
    InviteAccept {
        code: String,
    },
    InviteDelete {
        guild_id: String,
        invite_id: String,
    },
    RoleCreate {
        guild_id: String,
        name: String,
        color: Option<String>,
        permissions: Option<u64>,
    },
    RoleDelete {
        guild_id: String,
        role_id: String,
    },
    GuildMemberKick {
        guild_id: String,
        user_id: String,
    },
    GuildAuditLogFetch {
        guild_id: String,
        limit: i64,
    },
    GuildMemberListFetch {
        guild_id: String,
    },
    GuildRoleAssign {
        guild_id: String,
        user_id: String,
        role_id: String,
    },
    GuildRoleUnassign {
        guild_id: String,
        user_id: String,
        role_id: String,
    },
    GuildRoleListFetch {
        guild_id: String,
    },
    PresenceUpdate {
        status: String,
        custom_status: Option<String>,
        activity: Option<String>,
        /// Free-form text describing the current activity (e.g. "playing CS2").
        activity_text: Option<String>,
    },
    TypingStart {
        channel_id: String,
    },
    ReadReceipt {
        channel_id: String,
        last_read_message_id: String,
    },
    FriendRequest {
        target_user_id: String,
    },
    FriendAccept {
        user_id: String,
    },
    FriendDecline {
        user_id: String,
    },
    FriendRemove {
        user_id: String,
    },
    FriendList,
    BlockUser {
        user_id: String,
    },
    UnblockUser {
        user_id: String,
    },
    BlockList,
    ReactionAdd {
        channel_id: String,
        message_id: String,
        emoji: String,
    },
    ReactionRemove {
        channel_id: String,
        message_id: String,
        emoji: String,
    },
    MessageEdit {
        channel_id: String,
        message_id: String,
        content: String,
    },
    MessageDelete {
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
    E2eeDmSend {
        dm_id: String,
        ciphertext: Vec<u8>,
    },
    E2eeDmHistory {
        dm_id: String,
        limit: Option<i64>,
    },
    Disconnect,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WebhookOperation {
    Create,
    List,
    Rotate,
    Revoke,
}
impl WebhookOperation {
    pub fn packet_id(self) -> u16 {
        use crate::proto::payloads::PID_WEBHOOK_CREATE;
        use crate::proto::payloads::PID_WEBHOOK_LIST;
        use crate::proto::payloads::PID_WEBHOOK_REVOKE;
        use crate::proto::payloads::PID_WEBHOOK_ROTATE;
        match self {
            Self::Create => PID_WEBHOOK_CREATE,
            Self::List => PID_WEBHOOK_LIST,
            Self::Rotate => PID_WEBHOOK_ROTATE,
            Self::Revoke => PID_WEBHOOK_REVOKE,
        }
    }
}
