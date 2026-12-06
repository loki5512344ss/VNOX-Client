//! Separate forum threads; all data and mutation acknowledgements come from Gateway.
mod state;
use super::{
    slint::{ForumTopicItem, MainWindow, MessageItem},
    state::{ConnState, UiState},
};
use crate::AppState;
use crate::net::NetHandle;
use crate::proto::types::NetCommand;
use crate::proto::types::NetEvent;
use crate::proto::wire;
use slint::{Model, ModelRc, SharedString, VecModel};
pub use state::ForumState;
use std::{cell::RefCell, rc::Rc};

fn session(ui: &UiState) -> Option<String> {
    if ui.connection.authentication_required {
        return None;
    }
    match &ui.conn {
        ConnState::Connected { session_id, .. } => Some(session_id.clone()),
        _ => None,
    }
}
fn send(ui: &UiState, net: &NetHandle, command: NetCommand) {
    let Some(session_id) = session(ui) else {
        return;
    };
    let net = net.clone();
    tokio::spawn(async move {
        net.send(NetCommand::ForSession {
            session_id,
            command: Box::new(command),
        })
        .await;
    });
}
fn request(ui: &mut UiState, net: &NetHandle, operation: wire::ForumOperation, offset: u32) {
    if session(ui).is_none() || !visible(ui) {
        return;
    }
    if let Some(request) = ui.forum.request(operation, offset) {
        send(ui, net, NetCommand::ForumRequest(request));
    }
}
pub fn visible(ui: &UiState) -> bool {
    !ui.browsing_dms
        && !ui.showing_voice
        && ui.active_channel.as_ref().is_some_and(|id| {
            ui.channels.iter().any(|channel| {
                &channel.id == id
                    && channel.kind == "forum"
                    && channel.guild_id == ui.active_guild_id
            })
        })
}
/// Selection never touches voice membership, credentials, audio devices or capture.
pub fn select(state: &mut AppState, id: &str) {
    let channel_exists = state.ui.channels.iter().any(|channel| {
        channel.id == id && channel.kind == "forum" && channel.guild_id == state.ui.active_guild_id
    });
    if !channel_exists || session(&state.ui).is_none() {
        return;
    }
    state.ui.select_text_channel(id.to_owned());
    if !state.ui.forum.supported {
        state.ui.forum.channel_id = Some(id.to_owned());
        state.ui.forum.error = super::i18n::text("This server does not support forums yet.");
        return;
    }
    if state.ui.forum.channel_id.as_deref() == Some(id) && state.ui.forum.pending() {
        return;
    }
    state.ui.forum.select(id);
    send(
        &state.ui,
        &state.net,
        NetCommand::JoinChannel {
            channel_id: id.to_owned(),
        },
    );
}
pub fn tick(ui: &mut UiState) {
    ui.forum.timeout();
}
/// Observe lifecycle and a forum's view acknowledgement before issuing LIST/OPEN.
pub fn observe(ui: &mut UiState, net: &NetHandle, event: &NetEvent) {
    match event {
        NetEvent::Connected {
            forums, restored, ..
        } => {
            if !restored {
                ui.forum = ForumState::default();
            }
            ui.forum.supported = *forums;
            if *restored && let Some(id) = ui.forum.channel_id.clone() {
                ui.forum.select(&id);
            }
        }
        NetEvent::Disconnected { will_retry, .. } => {
            if !will_retry {
                ui.forum = ForumState::default();
            } else {
                ui.forum.suspend();
            }
        }
        NetEvent::ChannelState {
            channel_id,
            kind,
            members,
            ..
        } if kind == "forum"
            && !members.is_empty()
            && ui.forum.channel_id.as_deref() == Some(channel_id)
            && ui.forum.waiting_join.is_some() =>
        {
            ui.forum.waiting_join = None;
            ui.forum.joined = true;
            let operation = if ui.forum.topic_id.is_some() {
                wire::ForumOperation::Open
            } else {
                wire::ForumOperation::List
            };
            request(ui, net, operation, 0);
        }
        NetEvent::ChannelDeleted { channel_id }
            if ui.forum.channel_id.as_deref() == Some(channel_id) =>
        {
            ui.forum = ForumState::with_support(ui.forum.supported);
        }
        _ => (),
    }
}
pub fn result(ui: &mut UiState, result: wire::ForumResult) {
    ui.forum.result(result);
    remember_current_authors(ui);
}
pub fn changed(ui: &mut UiState, event: wire::ForumChanged) {
    ui.forum.changed(event);
    remember_current_authors(ui);
}
fn remember_current_authors(ui: &mut UiState) {
    let authors: Vec<_> = ui
        .forum
        .topics
        .iter()
        .filter_map(|topic| topic.author.clone())
        .chain(ui.forum.posts.iter().filter_map(|post| post.author.clone()))
        .collect();
    remember_authors(ui, authors.iter());
}
fn remember_authors<'a>(ui: &mut UiState, authors: impl Iterator<Item = &'a wire::MemberInfo>) {
    for author in authors {
        ui.user_names
            .entry(author.user_id.clone())
            .or_insert_with(|| author.nickname.clone());
        ui.member_profiles
            .entry(author.user_id.clone())
            .or_insert_with(|| (author.account_id.clone(), author.avatar_url.clone()));
    }
}
fn author(ui: &UiState, snapshot: Option<&wire::MemberInfo>) -> String {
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
    window.set_show_forum(show);
    if !show {
        return;
    }
    let forum = &ui.forum;
    window.set_forum_channel_name(
        ui.channels
            .iter()
            .find(|c| Some(&c.id) == ui.active_channel.as_ref())
            .map_or("", |c| c.name.as_str())
            .into(),
    );
    window.set_forum_supported(forum.supported);
    window.set_forum_loading(forum.loading());
    window.set_forum_busy(forum.busy());
    window.set_forum_creating(forum.creating);
    window.set_forum_topic_open(forum.topic_id.is_some());
    window.set_forum_title_draft(forum.title_draft.as_str().into());
    window.set_forum_body_draft(forum.body_draft.as_str().into());
    window.set_forum_reply_draft(forum.reply_draft.as_str().into());
    window.set_forum_error(super::i18n::text(&forum.error).into());
    window.set_forum_more_topics(forum.topics_offset.is_some());
    window.set_forum_more_replies(forum.posts_offset.is_some());
    window.set_forum_topic_title(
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
            updated: super::timestamps::format_at(topic.updated_at, &now).into(),
            excerpt: SharedString::default(),
            replies: topic.reply_count.min(i32::MAX as u32) as i32,
        })
        .collect();
    let posts: Vec<MessageItem> = forum
        .posts
        .iter()
        .filter_map(|post| {
            post.message.as_ref().map(|message| {
                let avatar = ui
                    .avatar_path_for(&message.sender_id, own_user_id)
                    .as_deref()
                    .map(super::avatar::central::image)
                    .unwrap_or_default();
                let name = author(ui, post.author.as_ref());
                MessageItem {
                    message_id: message.message_id.as_str().into(),
                    sender_id: message.sender_id.as_str().into(),
                    sender_name: name.as_str().into(),
                    timestamp: super::timestamps::format_at(message.timestamp, &now).into(),
                    content: message.content.as_str().into(),
                    media_source: message.content.as_str().into(),
                    show_author: true,
                    is_own: message.sender_id == own_user_id,
                    avatar_text: super::bridge::initials(&name),
                    has_avatar: avatar.size().width > 0,
                    avatar,
                    media_ratio: 1.0,
                    ..Default::default()
                }
            })
        })
        .collect();
    if !window.get_forum_topics().iter().eq(topics.iter().cloned()) {
        window.set_forum_topics(ModelRc::new(VecModel::from(topics)));
    }
    let current = window.get_forum_replies();
    if current.row_count() != posts.len()
        || !current
            .iter()
            .zip(posts.iter())
            .all(|(a, b)| super::bridge::same_message(&a, b))
    {
        window.set_forum_replies(ModelRc::new(VecModel::from(posts)));
    }
}

fn perform(state: &Rc<RefCell<AppState>>, operation: wire::ForumOperation, offset: u32) {
    let mut s = state.borrow_mut();
    let net = s.net.clone();
    request(&mut s.ui, &net, operation, offset);
}
pub fn wire(window: &MainWindow, state: &Rc<RefCell<AppState>>) {
    {
        let state = state.clone();
        window.on_forum_create(move || {
            let mut s = state.borrow_mut();
            if visible(&s.ui) {
                s.ui.forum.create();
            }
        });
    }
    {
        let state = state.clone();
        window.on_forum_cancel_create(move || {
            let mut s = state.borrow_mut();
            if !s.ui.forum.pending() {
                s.ui.forum.creating = false;
            }
        });
    }
    {
        let state = state.clone();
        window.on_forum_back(move || {
            let mut s = state.borrow_mut();
            if !s.ui.forum.pending() {
                s.ui.forum.creating = false;
                s.ui.forum.topic_id = None;
                s.ui.forum.error.clear();
            }
        });
    }
    {
        let state = state.clone();
        window.on_forum_refresh(move || {
            let mut s = state.borrow_mut();
            if !visible(&s.ui) || s.ui.forum.pending() {
                return;
            }
            if !s.ui.forum.joined {
                if let Some(id) = s.ui.forum.channel_id.clone() {
                    select(&mut s, &id);
                }
                return;
            }
            let operation = if s.ui.forum.topic_id.is_some() {
                wire::ForumOperation::Open
            } else {
                wire::ForumOperation::List
            };
            let net = s.net.clone();
            request(&mut s.ui, &net, operation, 0);
        });
    }
    {
        let state = state.clone();
        window.on_forum_open_topic(move |id| {
            let mut s = state.borrow_mut();
            if !visible(&s.ui) {
                return;
            }
            if let Some(request) = s.ui.forum.open(id.as_str()) {
                send(&s.ui, &s.net, NetCommand::ForumRequest(request));
            }
        });
    }
    {
        let state = state.clone();
        window.on_forum_submit_topic(move || perform(&state, wire::ForumOperation::Create, 0));
    }
    {
        let state = state.clone();
        window.on_forum_submit_reply(move || perform(&state, wire::ForumOperation::Reply, 0));
    }
    {
        let state = state.clone();
        window.on_forum_load_more_topics(move || {
            let offset = state.borrow().ui.forum.topics_offset;
            if let Some(offset) = offset {
                perform(&state, wire::ForumOperation::List, offset);
            }
        });
    }
    {
        let state = state.clone();
        window.on_forum_load_more_replies(move || {
            let offset = state.borrow().ui.forum.posts_offset;
            if let Some(offset) = offset {
                perform(&state, wire::ForumOperation::Open, offset);
            }
        });
    }
    {
        let state = state.clone();
        window.on_forum_title_edited(move |value| {
            state.borrow_mut().ui.forum.edit_title(value.to_string())
        });
    }
    {
        let state = state.clone();
        window.on_forum_body_edited(move |value| {
            state.borrow_mut().ui.forum.edit_body(value.to_string())
        });
    }
    {
        let state = state.clone();
        window.on_forum_reply_edited(move |value| {
            state.borrow_mut().ui.forum.edit_reply(value.to_string())
        });
    }
}
