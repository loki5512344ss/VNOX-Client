//! Shared conversions between typed v5 values and the client's existing strings.
use crate::proto::{
    types::{ChannelListItem, MemberInfo, NetEvent},
    v5::{self, ChannelKind, PresenceActivityType, PresenceStatus},
};

pub(super) fn presence_status_to_wire(value: &str) -> i32 {
    let status = match value.trim().to_ascii_lowercase().as_str() {
        "online" => PresenceStatus::Online,
        "idle" | "away" => PresenceStatus::Idle,
        "dnd" | "busy" | "do_not_disturb" => PresenceStatus::DoNotDisturb,
        "offline" => PresenceStatus::Offline,
        "invisible" => PresenceStatus::Invisible,
        _ => PresenceStatus::Unspecified,
    };
    status as i32
}

pub(super) fn activity_to_wire(value: Option<&str>) -> i32 {
    let activity = match value
        .unwrap_or_default()
        .trim()
        .to_ascii_lowercase()
        .as_str()
    {
        "playing" => PresenceActivityType::Playing,
        "listening" => PresenceActivityType::Listening,
        "watching" => PresenceActivityType::Watching,
        "streaming" => PresenceActivityType::Streaming,
        "custom" => PresenceActivityType::Custom,
        _ => PresenceActivityType::Unspecified,
    };
    activity as i32
}

pub(super) fn presence_status_text(value: i32) -> String {
    match PresenceStatus::try_from(value) {
        Ok(PresenceStatus::Online) => "ONLINE",
        Ok(PresenceStatus::Idle) => "IDLE",
        Ok(PresenceStatus::DoNotDisturb) => "DO_NOT_DISTURB",
        Ok(PresenceStatus::Offline) => "OFFLINE",
        Ok(PresenceStatus::Invisible) => "INVISIBLE",
        _ => "OFFLINE",
    }
    .into()
}

pub(super) fn activity_text(value: i32) -> Option<String> {
    match PresenceActivityType::try_from(value).ok()? {
        PresenceActivityType::Playing => Some("PLAYING"),
        PresenceActivityType::Listening => Some("LISTENING"),
        PresenceActivityType::Watching => Some("WATCHING"),
        PresenceActivityType::Streaming => Some("STREAMING"),
        PresenceActivityType::Custom => Some("CUSTOM"),
        PresenceActivityType::Unspecified => None,
    }
    .map(str::to_owned)
}

pub(super) fn channel_kind_to_wire(value: &str) -> i32 {
    let kind = match value.trim().to_ascii_lowercase().as_str() {
        "text" => ChannelKind::Text,
        "voice" => ChannelKind::Voice,
        "category" => ChannelKind::Category,
        "forum" => ChannelKind::Forum,
        _ => ChannelKind::Unspecified,
    };
    kind as i32
}

pub(super) fn channel_kind_text(value: i32) -> String {
    match ChannelKind::try_from(value) {
        Ok(ChannelKind::Text) => "text",
        Ok(ChannelKind::Voice) => "voice",
        Ok(ChannelKind::Category) => "category",
        Ok(ChannelKind::Forum) => "forum",
        Ok(ChannelKind::Unspecified) | Err(_) => "",
    }
    .into()
}

fn member_info(member: v5::MemberInfo) -> MemberInfo {
    MemberInfo {
        user_id: member.user_id,
        nickname: member.nickname,
        in_voice: member.in_voice,
        account_id: member.account_id,
        avatar_url: member.avatar_url,
    }
}

pub(super) fn channel_state(state: v5::ChannelState) -> NetEvent {
    NetEvent::ChannelState {
        channel_id: state.channel_id,
        channel_name: state.channel_name,
        kind: channel_kind_text(state.kind),
        members: state.members.into_iter().map(member_info).collect(),
        voice_endpoint: state.voice_endpoint,
        guild_id: state.guild_id,
        parent_id: state.parent_id,
        position: state.position,
    }
}

pub(super) fn channel_list_item(item: v5::ChannelListItem) -> ChannelListItem {
    ChannelListItem {
        channel_id: item.channel_id,
        channel_name: item.channel_name,
        kind: channel_kind_text(item.kind),
        guild_id: item.guild_id,
        parent_id: item.parent_id,
        position: item.position,
    }
}
