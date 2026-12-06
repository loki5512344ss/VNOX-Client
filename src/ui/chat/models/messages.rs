use crate::ui::state::UiState;
use slint::{ComponentHandle, Model, SharedString, VecModel};
use std::rc::Rc;
type MainWindow = crate::ui::slint::MainWindow;
type MessageItem = crate::ui::slint::MessageItem;
type ReactionItem = crate::ui::slint::ReactionItem;
use crate::ui::app::bridge::model::{initials, profile_avatar};
/// Reaction chips of a message in a stable order, with the bundled emoji image when known.
pub(in crate::ui) fn reaction_items(
    m: &crate::ui::state::ChatMessage,
    own_user_id: &str,
) -> Vec<ReactionItem> {
    let mut reactions: Vec<(&String, &Vec<String>)> = m
        .reactions
        .iter()
        .filter(|(_, users)| !users.is_empty())
        .collect();
    reactions.sort_by(|a, b| b.1.len().cmp(&a.1.len()).then_with(|| a.0.cmp(b.0)));
    reactions
        .into_iter()
        .map(|(emoji, users)| {
            let image = crate::ui::emoji::image_for_glyph(emoji);
            ReactionItem {
                emoji: SharedString::from(emoji.as_str()),
                has_image: image.is_some(),
                image: image.unwrap_or_default(),
                count: users.len().min(i32::MAX as usize) as i32,
                mine: users.iter().any(|u| u == own_user_id),
            }
        })
        .collect()
}

/// Field by field comparison; `ModelRc` fields (reactions) compare by identity otherwise and
/// would make every refresh look like a change.
pub(in crate::ui) fn same_message(a: &MessageItem, b: &MessageItem) -> bool {
    a.message_id == b.message_id
        && a.sender_id == b.sender_id
        && a.sender_name == b.sender_name
        && a.content == b.content
        && a.media_source == b.media_source
        && a.timestamp == b.timestamp
        && a.is_own == b.is_own
        && a.edited == b.edited
        && a.reply_to == b.reply_to
        && a.has_avatar == b.has_avatar
        && (!a.has_avatar || a.avatar == b.avatar)
        && a.avatar_text == b.avatar_text
        && a.show_author == b.show_author
        && a.reactions.iter().eq(b.reactions.iter())
}

pub(in crate::ui) fn set_messages(
    window: &MainWindow,
    state: &UiState,
    msgs: &[crate::ui::state::ChatMessage],
    own_user_id: &str,
) {
    let now = chrono::Local::now();
    let items: Vec<MessageItem> = msgs
        .iter()
        .enumerate()
        .map(|(index, m)| MessageItem {
            media_image: Default::default(),
            media_ready: false,
            media_status: Default::default(),
            media_ratio: 1.0,
            avatar: profile_avatar(state, &m.sender_id, own_user_id),
            has_avatar: profile_avatar(state, &m.sender_id, own_user_id)
                .size()
                .width
                > 0,
            avatar_text: initials(state.nick_for(&m.sender_id)),
            show_author: index == 0
                || msgs[index - 1].sender_id != m.sender_id
                || !crate::ui::platform::timestamps::same_day_at(
                    msgs[index - 1].timestamp,
                    m.timestamp,
                    &chrono::Local,
                )
                || m.timestamp.saturating_sub(msgs[index - 1].timestamp) > 300_000,
            message_id: SharedString::from(m.message_id.as_str()),
            sender_id: SharedString::from(m.sender_id.as_str()),
            sender_name: SharedString::from(state.nick_for(&m.sender_id)),
            media_source: m.content.as_str().into(),
            content: if m.content.starts_with("vnox-attachment:") {
                "".into()
            } else {
                m.content.as_str().into()
            },
            timestamp: SharedString::from(crate::ui::platform::timestamps::format_at(
                m.timestamp,
                &now,
            )),
            is_own: m.sender_id == own_user_id,
            edited: m.edited,
            reactions: Rc::new(VecModel::from(reaction_items(m, own_user_id))).into(),
            reply_to: SharedString::from(
                m.reply_to
                    .as_ref()
                    .map(|id| {
                        msgs.iter()
                            .find(|other| &other.message_id == id)
                            .map(|other| {
                                format!(
                                    "{}: {}",
                                    state.nick_for(&other.sender_id),
                                    other.content.chars().take(90).collect::<String>()
                                )
                            })
                            .unwrap_or_else(|| {
                                crate::ui::i18n::text("Original message unavailable")
                            })
                    })
                    .unwrap_or_default(),
            ),
        })
        .collect();
    let current = window
        .global::<crate::ui::slint::ChatState>()
        .get_messages();
    if current.row_count() != items.len()
        || !current
            .iter()
            .zip(items.iter())
            .all(|(a, b)| same_message(&a, b))
    {
        window
            .global::<crate::ui::slint::ChatState>()
            .set_messages(Rc::new(VecModel::from(items)).into());
    }
}

#[cfg(test)]
#[path = "../../../../tests/unit/ui__bridge__avatar_model_tests.rs"]
mod avatar_model_tests;
