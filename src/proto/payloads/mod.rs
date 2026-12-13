/// Wire payload types and packet ID constants.
pub const PID_HELLO: u16 = 0x0001;
pub const PID_AUTH: u16 = 0x0002;
pub const PID_SESSION: u16 = 0x0003;
pub const PID_PING: u16 = 0x0004;
pub const PID_PONG: u16 = 0x0005;
pub const PID_VOICE_PACKET: u16 = 0x0010;
pub const PID_CHAT_MESSAGE: u16 = 0x0020;
pub const PID_CHAT_HISTORY: u16 = 0x0021;
pub const PID_JOIN_CHANNEL: u16 = 0x0030;
pub const PID_LEAVE_CHANNEL: u16 = 0x0031;
pub const PID_CHANNEL_STATE: u16 = 0x0032;
pub const PID_CHANNEL_CREATE: u16 = 0x0033;
pub const PID_CHANNEL_DELETE: u16 = 0x0034;
pub const PID_CHANNEL_LIST: u16 = 0x0035;
pub const PID_CHANNEL_EDIT: u16 = 0x0036;
pub const PID_USER_JOIN: u16 = 0x0040;
pub const PID_USER_LEAVE: u16 = 0x0041;
pub const PID_DM_START: u16 = 0x0060;
pub const PID_DM_MESSAGE: u16 = 0x0061;
pub const PID_DM_HISTORY: u16 = 0x0062;
pub const PID_DM_READ_ACK: u16 = 0x0063;
pub const PID_MESSAGE_REACTION_ADD: u16 = 0x0066;
pub const PID_MESSAGE_REACTION_REMOVE: u16 = 0x0067;
pub const PID_MESSAGE_EDIT: u16 = 0x0068;
pub const PID_MESSAGE_DELETE: u16 = 0x0069;
pub const PID_READ_RECEIPT: u16 = 0x0064;
pub const PID_READ_RECEIPT_BROADCAST: u16 = 0x0065;
pub const PID_TYPING_START: u16 = 0x0070;
pub const PID_E2EE_DM_KEY_EXCHANGE: u16 = 0x0071;
pub const PID_E2EE_DM_KEY_EXCHANGE_ACK: u16 = 0x0072;
pub const PID_E2EE_DM_MESSAGE: u16 = 0x0073;
pub const PID_E2EE_DM_HISTORY: u16 = 0x0074;
pub const PID_GUILD_CREATE: u16 = 0x0100;
pub const PID_GUILD_DELETE: u16 = 0x0101;
pub const PID_GUILD_LIST: u16 = 0x0102;
pub const PID_GUILD_MEMBER_JOIN: u16 = 0x0103;
pub const PID_GUILD_MEMBER_LEAVE: u16 = 0x0104;
pub const PID_GUILD_MEMBER_KICK: u16 = 0x0105;
pub const PID_ROLE_CREATE: u16 = 0x0106;
pub const PID_ROLE_DELETE: u16 = 0x0107;
pub const PID_INVITE_CREATE: u16 = 0x0108;
pub const PID_INVITE_ACCEPT: u16 = 0x0109;
pub const PID_INVITE_DELETE: u16 = 0x010A;
pub const PID_USER_ROLE_UPDATE: u16 = 0x010B;
pub const PID_GUILD_AUDIT_LOG_FETCH: u16 = 0x010C;
pub const PID_GUILD_AUDIT_LOG: u16 = 0x010D;
pub const PID_GUILD_MEMBER_LIST_FETCH: u16 = 0x010E;
pub const PID_GUILD_MEMBER_LIST: u16 = 0x010F;
pub const PID_GUILD_ROLE_ASSIGN: u16 = 0x0110;
pub const PID_GUILD_ROLE_UNASSIGN: u16 = 0x0111;
pub const PID_GUILD_ROLE_LIST_FETCH: u16 = 0x0112;
pub const PID_GUILD_ROLE_LIST: u16 = 0x0113;
pub const PID_PERMISSION_CHECK: u16 = 0x0050;
pub const PID_PERMISSION_DENY: u16 = 0x0051;
pub const PID_PRESENCE_UPDATE: u16 = 0x0140;
pub const PID_PRESENCE_SYNC: u16 = 0x0141;
pub const PID_PRESENCE_EVENT: u16 = 0x0142;
pub const PID_FRIEND_REQUEST: u16 = 0x0150;
pub const PID_FRIEND_ACCEPT: u16 = 0x0151;
pub const PID_FRIEND_DECLINE: u16 = 0x0152;
pub const PID_FRIEND_REMOVE: u16 = 0x0153;
pub const PID_FRIEND_LIST: u16 = 0x0154;
pub const PID_BLOCK_USER: u16 = 0x0155;
pub const PID_UNBLOCK_USER: u16 = 0x0156;
pub const PID_BLOCK_LIST: u16 = 0x0157;
pub const PID_FRIEND_EVENT: u16 = 0x0158;
pub const PID_ERROR: u16 = 0x00F0;
pub const PID_DISCONNECT: u16 = 0x00FF;

pub const LNEX_VERSION: &str = "v4";
pub const HDR_SIZE: usize = 12;
pub const MAX_PAYLOAD: u32 = 4 * 1024 * 1024;

mod channel;
mod dm;
mod guild;

pub use channel::*;
pub use dm::*;
pub use guild::*;

pub const PID_MEDIA_CONTROL: u16 = 0x0180;
pub const PID_MEDIA_EVENT: u16 = 0x0181;
pub const PID_WEBHOOK_CREATE: u16 = 0x0200;
pub const PID_WEBHOOK_LIST: u16 = 0x0201;
pub const PID_WEBHOOK_ROTATE: u16 = 0x0202;
pub const PID_WEBHOOK_REVOKE: u16 = 0x0203;
pub const PID_WEBHOOK_RESULT: u16 = 0x0204;
pub const PID_WEBHOOK_LIST_RESULT: u16 = 0x0205;

pub const PID_WEBHOOK_ERROR_RESULT: u16 = 0x0206;

pub const PID_VOICE_SESSION: u16 = 0x0012;

pub const PID_VOICE_STATE: u16 = 0x0011;

pub const PID_ATTACHMENT_UPLOAD: u16 = 0x0220;
pub const PID_ATTACHMENT_FETCH: u16 = 0x0221;
pub const PID_ATTACHMENT_RESULT: u16 = 0x0222;

pub const PID_PROFILE_UPDATE: u16 = 0x0042;
pub const PID_PROFILE_UPDATED: u16 = 0x0043;

pub const PID_FORUM_REQUEST: u16 = 0x0240;
pub const PID_FORUM_RESULT: u16 = 0x0241;
pub const PID_FORUM_CHANGED: u16 = 0x0242;

pub const PID_NODE_SETTINGS_REQUEST: u16 = 0x0230;
pub const PID_NODE_SETTINGS_RESULT: u16 = 0x0231;
pub const PID_CLIENT_FEATURES: u16 = 0x0232;

pub const PID_DEVICE_REQUEST: u16 = 0x0250;
pub const PID_DEVICE_RESULT: u16 = 0x0251;
pub const PID_TO_DEVICE_REQUEST: u16 = 0x0252;
pub const PID_TO_DEVICE_RESULT: u16 = 0x0253;
pub const PID_OPAQUE_BLOB_REQUEST: u16 = 0x0254;
pub const PID_OPAQUE_BLOB_RESULT: u16 = 0x0255;

pub const PID_INVITE_BIND: u16 = 0x0256;
pub const PID_INVITE_RESULT: u16 = 0x0257;
