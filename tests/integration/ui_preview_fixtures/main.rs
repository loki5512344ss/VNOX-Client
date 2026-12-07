#[allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::todo,
    reason = "Slint generated code contains internal unwrap, panic, and todo calls."
)]
mod generated {
    slint::include_modules!();
}
use generated::{
    BookmarkItem, ChannelItem, DmItem, ForumTopicItem, FriendItem, GuildItem, MemberItem,
    MessageItem, ReactionItem, VoiceMemberItem,
};
#[path = "../../../examples/ui_preview/fixtures.rs"]
mod fixtures;

#[test]
fn mock_data_covers_sidebar_people_and_rich_messages() {
    use slint::Model;
    assert_eq!(fixtures::bookmarks().len(), 3);
    assert_eq!(fixtures::guilds(0).len(), 3);
    assert_eq!(fixtures::dms().len(), 5);
    assert!(fixtures::dms().iter().all(|dm| dm.unread > 0));
    assert_eq!(fixtures::friends().len(), 6);
    assert_eq!(fixtures::members().len(), 8);
    let channels = fixtures::channels();
    assert!(channels.iter().any(|c| c.kind == "voice"));
    assert!(channels.iter().any(|c| c.kind == "forum"));
    let messages = fixtures::messages();
    assert!((15..=25).contains(&messages.len()));
    let visible = &messages[..5];
    assert!(visible.iter().any(|m| !m.reply_to.is_empty()));
    assert!(visible.iter().any(|m| m.reactions.row_count() > 0));
    assert!(visible.iter().any(|m| m.media_ready));
    assert!(visible.iter().any(|m| m.content.contains(".pdf")));
    assert!(visible.iter().any(|m| m.content.contains("https://")));
    assert!(messages.iter().any(|m| m.content.len() > 200));
    assert!(!fixtures::voice_members().is_empty());
    assert!(!fixtures::topics().is_empty());
}
