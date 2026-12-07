//! Cross-check generated preview images against the real tile-color pipeline.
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
use fixtures::palette;

#[test]
fn generated_voice_avatars_produce_varied_tile_backgrounds_in_both_themes() {
    let people = fixtures::voice_members();
    let mut seeds = Vec::new();
    for member in people.iter().filter(|member| member.has_avatar) {
        let image = member.avatar.to_rgba8().expect("generated avatar pixels");
        assert!(!image.as_slice().is_empty());
        let pixels: Vec<[u8; 4]> = image
            .as_slice()
            .iter()
            .map(|pixel| [pixel.r, pixel.g, pixel.b, pixel.a])
            .collect();
        assert!(pixels.iter().any(|pixel| pixel[3] > 0));
        seeds.push(palette::dominant_color(
            &pixels,
            palette::initials_color(member.nickname.as_str()),
        ));
    }
    assert!(
        seeds.len() >= 3,
        "preview must exercise several generated avatars"
    );
    for light in [true, false] {
        let tiles: std::collections::HashSet<_> = seeds
            .iter()
            .map(|seed| palette::tile_color(*seed, light))
            .collect();
        assert!(
            tiles.len() >= 2,
            "preview avatars collapsed to the same tile background"
        );
    }
}

#[test]
fn preview_retains_a_nonempty_initials_only_voice_participant() {
    let people = fixtures::voice_members();
    let initials = people
        .iter()
        .find(|member| !member.has_avatar)
        .expect("preview must show the initials fallback");
    assert!(!initials.nickname.is_empty());
    assert!(!initials.avatar_text.is_empty());
}

#[test]
fn matching_people_have_identical_avatar_pixels_in_member_and_voice_lists() {
    let members = fixtures::members();
    for voice in fixtures::voice_members()
        .iter()
        .filter(|person| person.has_avatar)
    {
        let member = members
            .iter()
            .find(|person| person.nickname == voice.nickname)
            .expect("voice participant in member fixtures");
        assert!(member.has_avatar);
        assert_eq!(
            voice.avatar.to_rgba8().expect("voice pixels").as_slice(),
            member.avatar.to_rgba8().expect("member pixels").as_slice()
        );
    }
}
