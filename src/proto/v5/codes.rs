//! Error codes and capabilities: the single vocabulary shared by every v5 message.

pub use super::{Capability, ErrorCode};

/// Legacy v4 wire error codes, used only to convert pre-v5 payloads at the boundary.
#[repr(u32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LegacyErrorCode {
    VersionMismatch = 0x01,
    AuthFailed = 0x02,
    SessionExpired = 0x03,
    PermissionDenied = 0x04,
    ChannelNotFound = 0x05,
    RateLimited = 0x06,
    InvalidPacket = 0x07,
    NodeUnavailable = 0x08,
    GuildNotFound = 0x09,
    Blocked = 0x0A,
    Internal = 0xFF,
}

impl LegacyErrorCode {
    pub fn from_u32(value: u32) -> Option<Self> {
        match value {
            0x01 => Some(Self::VersionMismatch),
            0x02 => Some(Self::AuthFailed),
            0x03 => Some(Self::SessionExpired),
            0x04 => Some(Self::PermissionDenied),
            0x05 => Some(Self::ChannelNotFound),
            0x06 => Some(Self::RateLimited),
            0x07 => Some(Self::InvalidPacket),
            0x08 => Some(Self::NodeUnavailable),
            0x09 => Some(Self::GuildNotFound),
            0x0A => Some(Self::Blocked),
            0xFF => Some(Self::Internal),
            _ => None,
        }
    }
}

/// Decode a wire error code; an unknown value is treated as `INTERNAL`.
pub fn error_code_or_internal(value: i32) -> ErrorCode {
    ErrorCode::try_from(value).unwrap_or(ErrorCode::Internal)
}

/// Map a v4 gateway error code to its v5 name.
pub fn from_v4(code: LegacyErrorCode) -> ErrorCode {
    match code {
        LegacyErrorCode::VersionMismatch => ErrorCode::UnsupportedVersion,
        LegacyErrorCode::AuthFailed => ErrorCode::AuthFailed,
        LegacyErrorCode::SessionExpired => ErrorCode::SessionExpired,
        LegacyErrorCode::PermissionDenied | LegacyErrorCode::Blocked => ErrorCode::Forbidden,
        LegacyErrorCode::ChannelNotFound | LegacyErrorCode::GuildNotFound => ErrorCode::NotFound,
        LegacyErrorCode::RateLimited => ErrorCode::RateLimited,
        LegacyErrorCode::InvalidPacket => ErrorCode::InvalidRequest,
        LegacyErrorCode::NodeUnavailable => ErrorCode::Unavailable,
        LegacyErrorCode::Internal => ErrorCode::Internal,
    }
}

/// Map a legacy numeric v4 error code; unknown numeric values become `INTERNAL`.
pub fn from_v4_u32(value: u32) -> ErrorCode {
    LegacyErrorCode::from_u32(value)
        .map(from_v4)
        .unwrap_or(ErrorCode::Internal)
}

/// Map an old phase1 storage error number to its v5 name; unknown numbers become `INTERNAL`.
pub fn from_storage_error(value: i32) -> ErrorCode {
    match value {
        0 => ErrorCode::Unspecified,
        1 => ErrorCode::InvalidRequest,
        2 | 4 => ErrorCode::CapabilityRequired,
        3 => ErrorCode::AuthFailed,
        5 => ErrorCode::Forbidden,
        6 => ErrorCode::NotFound,
        7 | 8 => ErrorCode::Conflict,
        9 => ErrorCode::QuotaExceeded,
        10 => ErrorCode::RateLimited,
        11 => ErrorCode::Internal,
        12 => ErrorCode::NotSupported,
        _ => ErrorCode::Internal,
    }
}

/// Capabilities present in both lists, ascending, without duplicates. Unknown and
/// unspecified values are ignored and never echoed.
pub fn negotiate(offered: &[i32], wanted: &[i32]) -> Vec<Capability> {
    let offered = known_capabilities(offered);
    let mut agreed: Vec<Capability> = known_capabilities(wanted)
        .into_iter()
        .filter(|c| offered.contains(c))
        .collect();
    agreed.sort_by_key(|c| *c as i32);
    agreed.dedup();
    agreed
}

/// Known, specified capabilities from raw wire numbers, in wire order. Unknown and
/// unspecified values are dropped.
pub fn known_capabilities(values: &[i32]) -> Vec<Capability> {
    values
        .iter()
        .filter_map(|v| Capability::try_from(*v).ok())
        .filter(|c| *c != Capability::Unspecified)
        .collect()
}

/// Wire numbers of the given capabilities.
pub fn capability_numbers(caps: &[Capability]) -> Vec<i32> {
    caps.iter().map(|c| *c as i32).collect()
}

/// Client capabilities requested during the v5 handshake.
pub const CLIENT_CAPABILITIES: &[Capability] = &[
    Capability::LiveProfiles,
    Capability::NodeSettings,
    Capability::ChannelStructure,
    Capability::Forums,
    Capability::DeviceDelivery,
    Capability::LivekitVoice,
];
