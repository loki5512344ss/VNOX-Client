#[allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::todo,
    reason = "Slint generated code contains internal assertions"
)]
mod generated {
    slint::include_modules!();
}
use generated::{
    BookmarkItem, ChannelItem, DmItem, ForumTopicItem, FriendItem, GuildItem, MemberItem,
    MessageItem, ReactionItem, VoiceMemberItem,
};
#[path = "../../../examples/ui_preview/fixtures.rs"]
#[allow(
    dead_code,
    unused_imports,
    reason = "this test exercises only a fixture subset"
)]
mod fixtures;

#[test]
fn portraits_have_transparent_corners_and_antialiased_circle_edges() {
    let pixels = fixtures::own_avatar().to_rgba8().unwrap();
    let at = |x: usize, y: usize| pixels.as_slice()[y * 256 + x];
    for (x, y) in [(0, 0), (255, 0), (0, 255), (255, 255)] {
        assert_eq!(at(x, y).a, 0, "corner ({x}, {y}) must reveal any backdrop");
    }
    assert_eq!(at(128, 128).a, 255);
    assert!(pixels.as_slice().iter().any(|p| p.a > 0 && p.a < 255));
    for y in 0..256 {
        for x in 0..256 {
            assert_eq!(at(x, y).a, at(255 - x, y).a);
            assert_eq!(at(x, y).a, at(x, 255 - y).a);
        }
    }
}

#[test]
fn generated_portrait_has_supersampled_contours() {
    let pixels = fixtures::own_avatar()
        .to_rgba8()
        .expect("generated portrait");
    assert_eq!((pixels.width(), pixels.height()), (256, 256));
    let colors: std::collections::HashSet<_> = pixels
        .as_slice()
        .iter()
        .map(|pixel| (pixel.r, pixel.g, pixel.b))
        .collect();
    assert!(
        colors.len() > 16,
        "expected mixed contour pixels, found only {} RGB colors",
        colors.len()
    );
}

#[test]
fn voice_preview_has_three_distinct_repeatable_avatars_and_initials_fallback() {
    let people = fixtures::voice_members();
    let repeated = fixtures::voice_members();
    assert_eq!(people.len(), 4);
    for (index, member) in people.iter().enumerate() {
        assert_eq!(member.has_avatar, index < 3);
        if index < 3 {
            let pixels = member.avatar.to_rgba8().expect("generated avatar pixels");
            assert_eq!(pixels.width(), 256);
            assert_eq!(pixels.height(), 256);
            assert_eq!(
                pixels.as_slice(),
                repeated[index]
                    .avatar
                    .to_rgba8()
                    .expect("repeat pixels")
                    .as_slice()
            );
            if index > 0 {
                assert_ne!(
                    pixels.as_slice(),
                    people[0]
                        .avatar
                        .to_rgba8()
                        .expect("first pixels")
                        .as_slice()
                );
            }
        } else {
            assert!(!member.avatar_text.is_empty());
        }
    }
}

#[test]
fn own_avatar_matches_the_voice_and_member_fixtures() {
    let own = fixtures::own_avatar().to_rgba8().expect("own pixels");
    assert_eq!(
        own.as_slice(),
        fixtures::voice_members()[0]
            .avatar
            .to_rgba8()
            .expect("voice pixels")
            .as_slice()
    );
    assert_eq!(
        own.as_slice(),
        fixtures::members()[0]
            .avatar
            .to_rgba8()
            .expect("member pixels")
            .as_slice()
    );
}

#[test]
fn messages_friends_and_dms_reuse_member_avatar_pixels_and_fallbacks() {
    let members = fixtures::members();
    let check = |name: &str, has_avatar: bool, avatar: &slint::Image| {
        let member = members
            .iter()
            .find(|member| member.nickname == name)
            .unwrap();
        assert_eq!(has_avatar, member.has_avatar, "{name}");
        if has_avatar {
            assert_eq!(
                avatar.to_rgba8().unwrap().as_slice(),
                member.avatar.to_rgba8().unwrap().as_slice(),
                "{name}"
            );
        } else {
            assert_eq!(avatar.size().width, 0, "{name}");
        }
    };
    for message in fixtures::messages() {
        check(&message.sender_name, message.has_avatar, &message.avatar);
    }
    for friend in fixtures::friends() {
        check(&friend.nickname, friend.has_avatar, &friend.avatar);
    }
    for dm in fixtures::dms() {
        check(&dm.name, dm.has_avatar, &dm.avatar);
    }
}
