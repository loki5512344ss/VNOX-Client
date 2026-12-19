//! Separate forum threads; all data and mutation acknowledgements come from Gateway.
use slint::ComponentHandle;

use crate::proto::types::ForumAuthor;
use crate::ui::{
    slint::{ForumTopicItem, MainWindow, MessageItem},
    state::UiState,
};
use slint::{Model, ModelRc, SharedString, VecModel};

use super::visible;
fn author(ui: &UiState, snapshot: Option<&ForumAuthor>) -> String {
    snapshot
        .map(|author| {
            ui.user_names
                .get(&author.user_id)
                .cloned()
                .unwrap_or_else(|| author.nickname.clone())
        })
        .unwrap_or_default()
}

pub fn sync(window: &MainWindow, ui: &UiState, own_user_id: &str) {
    let show = visible(ui);
    window
        .global::<crate::ui::slint::NavState>()
        .set_show_forum(show);
    if !show {
        return;
    }
    let forum = &ui.forum;
    window
        .global::<crate::ui::slint::ChatState>()
        .set_forum_channel_name(
            ui.channels
                .iter()
                .find(|c| Some(&c.id) == ui.active_channel.as_ref())
                .map_or("", |c| c.name.as_str())
                .into(),
        );
    window
        .global::<crate::ui::slint::ChatState>()
        .set_forum_supported(forum.supported);
    window
        .global::<crate::ui::slint::ChatState>()
        .set_forum_loading(forum.loading());
    window
        .global::<crate::ui::slint::ChatState>()
        .set_forum_busy(forum.busy());
    window
        .global::<crate::ui::slint::ChatState>()
        .set_forum_creating(forum.creating);
    window
        .global::<crate::ui::slint::ChatState>()
        .set_forum_topic_open(forum.topic_id.is_some());
    window
        .global::<crate::ui::slint::ChatState>()
        .set_forum_title_draft(forum.title_draft.as_str().into());
    window
        .global::<crate::ui::slint::ChatState>()
        .set_forum_body_draft(forum.body_draft.as_str().into());
    window
        .global::<crate::ui::slint::ChatState>()
        .set_forum_reply_draft(forum.reply_draft.as_str().into());
    window
        .global::<crate::ui::slint::ChatState>()
        .set_forum_error(crate::ui::i18n::text(&forum.error).into());
    window
        .global::<crate::ui::slint::ChatState>()
        .set_forum_more_topics(forum.topics_offset.is_some());
    window
        .global::<crate::ui::slint::ChatState>()
        .set_forum_more_replies(forum.posts_offset.is_some());
    window
        .global::<crate::ui::slint::ChatState>()
        .set_forum_topic_title(
            forum
                .topics
                .iter()
                .find(|t| Some(&t.topic_id) == forum.topic_id.as_ref())
                .map_or("", |t| t.title.as_str())
                .into(),
        );
    let now = chrono::Local::now();
    let topics: Vec<ForumTopicItem> = forum
        .topics
        .iter()
        .map(|topic| ForumTopicItem {
            id: topic.topic_id.as_str().into(),
            title: topic.title.as_str().into(),
            author: author(ui, topic.author.as_ref()).into(),
            updated: crate::ui::platform::timestamps::format_at(topic.updated_at, &now).into(),
            excerpt: SharedString::default(),
            replies: topic.reply_count.min(i32::MAX as u32) as i32,
        })
        .collect();
    let posts: Vec<MessageItem> = forum
        .posts
        .iter()
        .enumerate()
        .filter_map(|(index, post)| {
            post.message.as_ref().map(|message| {
                let previous = forum.posts[..index]
                    .iter()
                    .rev()
                    .find_map(|p| p.message.as_ref());
                let same_day = previous.is_some_and(|p| {
                    crate::ui::platform::timestamps::same_day_at(
                        p.timestamp,
                        message.timestamp,
                        &chrono::Local,
                    )
                });
                let avatar = ui
                    .avatar_path_for(&message.sender_id, own_user_id)
                    .as_deref()
                    .map(crate::ui::avatar::central::image)
                    .unwrap_or_default();
                let name = author(ui, post.author.as_ref());
                MessageItem {
                    message_id: message.message_id.as_str().into(),
                    sender_id: message.sender_id.as_str().into(),
                    sender_name: name.as_str().into(),
                    timestamp: crate::ui::platform::timestamps::format_at(message.timestamp, &now)
                        .into(),
                    content: if message.content.starts_with("vnox-attachment:") {
                        Default::default()
                    } else {
                        message.content.as_str().into()
                    },
                    media_source: message.content.as_str().into(),
                    show_author: previous.is_none_or(|p| {
                        crate::ui::chat::behavior::starts_group(
                            &p.sender_id,
                            &message.sender_id,
                            p.timestamp,
                            message.timestamp,
                            same_day,
                            message.reply_to.is_some(),
                        )
                    }),
                    date_label: if same_day {
                        Default::default()
                    } else {
                        crate::ui::chat::models::messages::date_label(message.timestamp)
                    },
                    links: crate::ui::chat::models::messages::links(&message.content),
                    is_own: message.sender_id == own_user_id,
                    avatar_text: crate::ui::app::bridge::model::initials(&name),
                    has_avatar: avatar.size().width > 0,
                    avatar,
                    media_ratio: 1.0,
                    ..Default::default()
                }
            })
        })
        .collect();
    if !window
        .global::<crate::ui::slint::ChatState>()
        .get_forum_topics()
        .iter()
        .eq(topics.iter().cloned())
    {
        window
            .global::<crate::ui::slint::ChatState>()
            .set_forum_topics(ModelRc::new(VecModel::from(topics)));
    }
    let current = window
        .global::<crate::ui::slint::ChatState>()
        .get_forum_replies();
    crate::ui::chat::models::messages::update_messages(current, posts, |model| {
        window
            .global::<crate::ui::slint::ChatState>()
            .set_forum_replies(model);
    });
}
