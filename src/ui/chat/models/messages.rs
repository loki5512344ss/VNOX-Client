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
                people: users.join("\n").into(),
            }
        })
        .collect()
}

/// Field by field comparison; `ModelRc` fields (reactions) compare by identity otherwise and
/// would make every refresh look like a change.
pub(in crate::ui) fn same_message(a: &MessageItem, b: &MessageItem) -> bool {
    if a.delivery_state != b.delivery_state || a.delivery_error != b.delivery_error {
        return false;
    }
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
        && a.date_label == b.date_label
        && a.links.iter().eq(b.links.iter())
        && a.reactions.iter().eq(b.reactions.iter())
}

/// Extract unique HTTPS links; direct image previews already have their own presentation.
pub(in crate::ui) fn links(content: &str) -> slint::ModelRc<SharedString> {
    let preview = crate::ui::chat::media::images::image_url(content);
    let mut links = Vec::new();
    for token in content.split_whitespace() {
        let mut token = token.trim_start_matches(|c| {
            matches!(
                c,
                '<' | '>' | '"' | '\'' | '(' | ')' | '[' | ']' | ',' | ';'
            )
        });
        loop {
            token = token.trim_end_matches(['<', '>', '"', '\'', ',', ';']);
            let opening = match token.as_bytes().last() {
                Some(b')') => b'(',
                Some(b']') => b'[',
                _ => break,
            };
            let closing = if opening == b'(' { b')' } else { b']' };
            let opens = token.bytes().filter(|&b| b == opening).count();
            let closes = token.bytes().filter(|&b| b == closing).count();
            if closes <= opens {
                break;
            }
            token = &token[..token.len() - 1];
        }
        if let Ok(url) = reqwest::Url::parse(token)
            && url.scheme() == "https"
            && url.host_str().is_some()
            && preview.as_deref() != Some(url.as_str())
        {
            let link = SharedString::from(token);
            if !links.contains(&link) {
                links.push(link);
            }
        }
    }
    Rc::new(VecModel::from(links)).into()
}

pub(in crate::ui) fn date_label(timestamp: i64) -> SharedString {
    use chrono::TimeZone;
    chrono::Local
        .timestamp_millis_opt(timestamp)
        .single()
        .map(|date| date.format("%d.%m.%Y").to_string())
        .unwrap_or_default()
        .into()
}

/// Reconcile by message ID so new rows never recreate existing TextInputs.
pub(in crate::ui) fn update_messages(
    current: slint::ModelRc<MessageItem>,
    items: Vec<MessageItem>,
    set: impl FnOnce(slint::ModelRc<MessageItem>),
) {
    let Some(model) = current.as_any().downcast_ref::<VecModel<MessageItem>>() else {
        set(Rc::new(VecModel::from(items)).into());
        return;
    };
    for (row, mut item) in items.iter().cloned().enumerate() {
        if let Some(old) = model.row_data(row) {
            if old.message_id != item.message_id {
                if let Some(found) = (row + 1..model.row_count()).find(|&i| {
                    model
                        .row_data(i)
                        .is_some_and(|m| m.message_id == item.message_id)
                }) {
                    for _ in row..found {
                        model.remove(row);
                    }
                } else {
                    model.insert(row, item);
                    continue;
                }
            }
            if let Some(old) = model.row_data(row) {
                if same_message(&old, &item) {
                    continue;
                }
                if old.media_source == item.media_source {
                    item.media_image = old.media_image;
                    item.media_ready = old.media_ready;
                    item.media_animated = old.media_animated;
                    item.media_ratio = old.media_ratio;
                    item.media_status = old.media_status;
                }
                model.set_row_data(row, item);
            }
        } else {
            model.push(item);
        }
    }
    while model.row_count() > items.len() {
        model.remove(model.row_count() - 1);
    }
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
            delivery_state: state
                .olm_outbox
                .get(&m.message_id)
                .map(|pending| match pending.state {
                    crate::ui::state::dm::DmDelivery::Sending => "sending",
                    crate::ui::state::dm::DmDelivery::Sent
                        if !msgs[index + 1..].iter().any(|next| {
                            state.olm_outbox.get(&next.message_id).is_some_and(|entry| {
                                entry.state == crate::ui::state::dm::DmDelivery::Sent
                            })
                        }) =>
                    {
                        "sent"
                    }
                    crate::ui::state::dm::DmDelivery::Sent => "",
                    crate::ui::state::dm::DmDelivery::Failed(_) => "failed",
                })
                .unwrap_or_default()
                .into(),
            delivery_error: state
                .olm_outbox
                .get(&m.message_id)
                .and_then(|pending| match &pending.state {
                    crate::ui::state::dm::DmDelivery::Failed(error) => Some(error.as_str()),
                    _ => None,
                })
                .unwrap_or_default()
                .into(),
            media_image: Default::default(),
            media_ready: false,
            media_animated: false,
            media_status: Default::default(),
            media_ratio: 1.0,
            avatar: profile_avatar(state, &m.sender_id, own_user_id),
            has_avatar: profile_avatar(state, &m.sender_id, own_user_id)
                .size()
                .width
                > 0,
            avatar_text: initials(state.nick_for(&m.sender_id)),
            show_author: index == 0
                || super::super::behavior::starts_group(
                    &msgs[index - 1].sender_id,
                    &m.sender_id,
                    msgs[index - 1].timestamp,
                    m.timestamp,
                    crate::ui::platform::timestamps::same_day_at(
                        msgs[index - 1].timestamp,
                        m.timestamp,
                        &chrono::Local,
                    ),
                    m.reply_to.is_some(),
                ),
            date_label: if index == 0
                || !crate::ui::platform::timestamps::same_day_at(
                    msgs[index - 1].timestamp,
                    m.timestamp,
                    &chrono::Local,
                ) {
                date_label(m.timestamp)
            } else {
                Default::default()
            },
            links: links(&m.content),
            message_id: SharedString::from(m.message_id.as_str()),
            sender_id: SharedString::from(m.sender_id.as_str()),
            sender_name: if state.active_dm_id.is_some() {
                crate::ui::home::display::names::account_name(state, &m.sender_id).into()
            } else {
                SharedString::from(state.nick_for(&m.sender_id))
            },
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
            is_own: m.sender_id == own_user_id
                || state
                    .olm_ready
                    .as_ref()
                    .is_some_and(|(_, own)| own == &m.sender_id)
                || state.olm_outbox.contains_key(&m.message_id),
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
    update_messages(current, items, |model| {
        window
            .global::<crate::ui::slint::ChatState>()
            .set_messages(model);
    });
}

#[cfg(test)]
#[path = "../../../../tests/unit/ui/bridge/avatar_model_tests.rs"]
mod avatar_model_tests;
