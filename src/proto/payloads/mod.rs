/// Wire payload types and packet ID constants.
pub const PID_HELLO: u16 = 0x0001;
pub const PID_AUTH: u16 = 0x0002;
pub const PID_SESSION: u16 = 0x0003;
pub const PID_PING: u16 = 0x0004;
pub const PID_PONG: u16 = 0x0005;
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
pub const PID_ERROR: u16 = 0x00F0;
pub const PID_DISCONNECT: u16 = 0x00FF;

pub const LNEX_VERSION: &str = "v5";
pub const HDR_SIZE: usize = 12;
pub const MAX_PAYLOAD: u32 = 4 * 1024 * 1024;

mod channel;
mod guild;

pub use channel::*;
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
