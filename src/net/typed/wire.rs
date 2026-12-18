//! Shared conversions between typed v5 values and the client's existing strings.
use crate::proto::v5::{PresenceActivityType, PresenceStatus};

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
    let activity = match value.unwrap_or_default().trim().to_ascii_lowercase().as_str() {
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
