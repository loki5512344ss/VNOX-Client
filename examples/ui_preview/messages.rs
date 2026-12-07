//! Rich offline content: dates, grouped authors, Unicode and inert link chips.
use crate::{MessageItem, ReactionItem};
use slint::{Image, ModelRc, Rgb8Pixel, SharedPixelBuffer, VecModel};
use std::rc::Rc;

fn reactions() -> ModelRc<ReactionItem> {
    Rc::new(VecModel::from(vec![
        ReactionItem {
            emoji: "👍".into(),
            image: emoji_image(include_bytes!("../../src/ui/slint/assets/emoji/1f44d.png")),
            has_image: true,
            count: 5,
            mine: true,
            people: "person-0\nperson-1\nperson-2\nperson-3\nperson-4".into(),
        },
        ReactionItem {
            emoji: "❤️".into(),
            image: emoji_image(include_bytes!(
                "../../src/ui/slint/assets/emoji/2764-fe0f.png"
            )),
            has_image: true,
            count: 3,
            people: "person-1\nperson-2\nperson-3".into(),
            ..Default::default()
        },
    ]))
    .into()
}

pub(crate) fn emoji_image(bytes: &[u8]) -> Image {
    let Ok(image) = image::load_from_memory(bytes) else {
        return Image::default();
    };
    let rgba = image.to_rgba8();
    Image::from_rgba8(SharedPixelBuffer::clone_from_slice(
        rgba.as_raw(),
        rgba.width(),
        rgba.height(),
    ))
}

fn landscape() -> Image {
    let mut pixels = SharedPixelBuffer::<Rgb8Pixel>::new(360, 100);
    for (index, pixel) in pixels.make_mut_slice().iter_mut().enumerate() {
        let x = index % 360;
        let y = index / 360;
        *pixel = if y > 55 + x.abs_diff(180) / 9 {
            Rgb8Pixel::new(57, 103, 101)
        } else if y > 25 + x.abs_diff(90) / 6 {
            Rgb8Pixel::new(92, 123, 145)
        } else {
            Rgb8Pixel::new(220, 179, 137)
        };
    }
    Image::from_rgb8(pixels)
}

pub fn messages() -> Vec<MessageItem> {
    let authors = [
        ("Maya Chen", "MC"),
        ("Alex Morgan", "AM"),
        ("Noah Rivera", "NR"),
        ("Sofia Anders", "SA"),
    ];
    let texts = [
        "The new community space is ready. Привет 👩🏽‍💻 — 世界!",
        "Love the warm palette! Preview notes: https://example.com/design",
        "Shared file: community-guide.pdf · 2.4 MB · PDF document",
        "A little landscape study for the welcome screen.",
        "One thought for the next iteration: let's leave more space for conversation and make the smaller details feel intentional. The channel list should be easy to scan, the voice room should feel welcoming, and longer messages should remain comfortable to read on a laptop.",
        "Good morning, everyone!",
        "Today's focus: navigation and readable typography.",
        "I have a few sketches to share after lunch.",
        "The Workshop room is open for a quiet co-working session.",
        "Thanks for collecting all that feedback.",
        "Can we try the layout at a smaller window size too?",
        "Yes — the member list can be toggled from the header.",
        "I'll write up the results in the forum.",
        "See you at the weekend playtest!",
        "Sounds good. I'll bring the updated prototype.",
        "Quick recap: https://example.com/design — the next mock is ready.",
        "Replying to Maya: the spacing feels much better now.",
        "Shared file: release-checklist.pdf · 840 KB · PDF document",
        "One last landscape before we wrap up.",
        "Great work today, everyone. Let's continue in the Lounge!",
    ];
    let image = landscape();
    texts
        .into_iter()
        .enumerate()
        .map(|(index, text)| {
            let author = if index == 2 { 1 } else { index % authors.len() };
            let (name, initials) = authors[author];
            let member = super::members()
                .into_iter()
                .find(|member| member.nickname == name);
            let mut message = MessageItem {
                message_id: format!("message-{index}").into(),
                sender_id: format!("person-{}", [1, 0, 2, 3][author]).into(),
                sender_name: name.into(),
                avatar_text: initials.into(),
                has_avatar: member.as_ref().is_some_and(|member| member.has_avatar),
                avatar: member.map(|member| member.avatar).unwrap_or_default(),
                content: text.into(),
                media_source: text.into(),
                timestamp: format!("12:{:02}", 20 + index).into(),
                is_own: author == 1,
                show_author: index != 2,
                date_label: match index {
                    0 => "06.12.2026".into(),
                    5 => "07.12.2026".into(),
                    _ => Default::default(),
                },
                edited: index == 1,
                ..Default::default()
            };
            if matches!(index, 1 | 15) {
                message.links =
                    Rc::new(VecModel::from(vec!["https://example.com/design".into()])).into();
            }
            if matches!(index, 0 | 16) {
                message.reply_to = "Maya Chen: A calmer home for our community".into();
                message.reactions = reactions();
            }
            if matches!(index, 3 | 18) {
                message.media_image = image.clone();
                message.media_ready = true;
                message.media_ratio = 3.6;
            }
            message
        })
        .collect()
}
