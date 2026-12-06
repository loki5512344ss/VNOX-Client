//! Deterministic fixtures. Images are constructed from pixels, never read from disk.
use crate::{BookmarkItem, ChannelItem, DmItem, FriendItem, GuildItem, MemberItem};
use crate::{ForumTopicItem, VoiceMemberItem};
#[path = "messages.rs"]
mod message_fixtures;
pub use message_fixtures::messages;

const PEOPLE: [(&str, &str, &str, &str); 8] = [
    ("Alex Morgan", "AM", "online", "Designing the next release"),
    ("Maya Chen", "MC", "online", "In the Lounge"),
    ("Noah Rivera", "NR", "idle", "Back in a few minutes"),
    ("Sofia Anders", "SA", "dnd", "Focusing on a prototype"),
    ("Leo Tanaka", "LT", "online", "Reviewing pull requests"),
    ("Amira Okafor", "AO", "online", "Sketching new ideas"),
    ("Oliver Reed", "OR", "offline", "Last seen yesterday"),
    ("Elena Petrova", "EP", "idle", "Taking a break"),
];

fn id(index: usize) -> slint::SharedString {
    format!("person-{index}").into()
}

pub fn bookmarks() -> Vec<BookmarkItem> {
    [
        ("VNOX Community", "community.example:7600"),
        ("Design Lab", "design.example:7600"),
        ("Weekend Crew", "weekend.example:7600"),
    ]
    .into_iter()
    .map(|(name, address)| BookmarkItem {
        name: name.into(),
        address: address.into(),
    })
    .collect()
}
pub fn guilds(selected: i32) -> Vec<GuildItem> {
    [
        ("VNOX Community", "VX"),
        ("Design Lab", "DL"),
        ("Weekend Crew", "WC"),
    ]
    .into_iter()
    .enumerate()
    .map(|(index, (name, short_name))| GuildItem {
        guild_id: format!("guild-{index}").into(),
        name: name.into(),
        short_name: short_name.into(),
        selected: i32::try_from(index).ok() == Some(selected),
    })
    .collect()
}
pub fn dms() -> Vec<DmItem> {
    PEOPLE
        .iter()
        .enumerate()
        .skip(1)
        .take(5)
        .map(|(index, person)| DmItem {
            dm_id: id(index),
            name: person.0.into(),
            unread: i32::try_from(index).unwrap_or(1),
        })
        .collect()
}
pub fn friends() -> Vec<FriendItem> {
    PEOPLE
        .iter()
        .enumerate()
        .skip(1)
        .take(6)
        .map(|(index, person)| FriendItem {
            user_id: id(index),
            nickname: person.0.into(),
            avatar_text: person.1.into(),
            status: person.2.into(),
            status_label: person.3.into(),
        })
        .collect()
}
pub fn members() -> Vec<MemberItem> {
    PEOPLE
        .iter()
        .enumerate()
        .map(|(index, person)| MemberItem {
            user_id: id(index),
            nickname: person.0.into(),
            avatar_text: person.1.into(),
            presence: person.2.into(),
            status: person.3.into(),
            is_own: index == 0,
            ..Default::default()
        })
        .collect()
}
pub fn channels() -> Vec<ChannelItem> {
    [
        ("welcome", "welcome", "text"),
        ("general", "general", "text"),
        ("design", "design-reviews", "text"),
        ("showcase", "showcase", "text"),
        ("forum", "ideas-and-feedback", "forum"),
        ("lounge", "Lounge", "voice"),
        ("workshop", "Workshop", "voice"),
        ("music", "Music & chill", "voice"),
    ]
    .into_iter()
    .map(|(channel_id, name, kind)| ChannelItem {
        channel_id: channel_id.into(),
        name: name.into(),
        kind: kind.into(),
        is_global: true,
        ..Default::default()
    })
    .collect()
}
pub fn voice_members() -> Vec<VoiceMemberItem> {
    PEOPLE
        .iter()
        .enumerate()
        .take(4)
        .map(|(index, person)| VoiceMemberItem {
            user_id: id(index),
            nickname: person.0.into(),
            avatar_text: person.1.into(),
            speaking: index == 1,
            is_own: index == 0,
            ..Default::default()
        })
        .collect()
}
pub fn topics() -> Vec<ForumTopicItem> {
    [
        (
            "A calmer home for our community",
            "Maya Chen",
            "Share your ideas for the next community update.",
            12,
        ),
        (
            "Show us your workspace",
            "Noah Rivera",
            "A place for desk setups, sketches and creative inspiration.",
            8,
        ),
        (
            "Weekend playtest — everyone welcome",
            "Sofia Anders",
            "Saturday, 18:00 UTC. Bring a friend and your feedback!",
            24,
        ),
        (
            "Voice room etiquette & quick tips",
            "Alex Morgan",
            "A short guide to making everyone feel at home.",
            6,
        ),
    ]
    .into_iter()
    .enumerate()
    .map(
        |(index, (title, author, excerpt, replies))| ForumTopicItem {
            id: format!("topic-{index}").into(),
            title: title.into(),
            author: author.into(),
            updated: "Today · 12:40".into(),
            excerpt: excerpt.into(),
            replies,
        },
    )
    .collect()
}
