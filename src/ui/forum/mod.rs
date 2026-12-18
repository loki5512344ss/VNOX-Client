//! Separate forum threads; all data and mutation acknowledgements come from Gateway.

use crate::AppState;
use crate::net::NetHandle;
use crate::proto::types::NetCommand;
use crate::proto::types::NetEvent;
use crate::proto::types::{ForumAuthor, ForumChanged, ForumOperation, ForumResult};
use crate::ui::state::{ConnState, UiState};

mod bindings;
mod model;
mod state;
pub use bindings::wire;
pub use model::sync;
pub use state::ForumState;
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

fn request(ui: &mut UiState, net: &NetHandle, operation: ForumOperation, offset: u32) {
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
        state.ui.forum.error = crate::ui::i18n::text("This server does not support forums yet.");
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
                ForumOperation::Open
            } else {
                ForumOperation::List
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

pub fn result(ui: &mut UiState, result: ForumResult) {
    ui.forum.result(result);
    remember_current_authors(ui);
}

pub fn changed(ui: &mut UiState, event: ForumChanged) {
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

fn remember_authors<'a>(ui: &mut UiState, authors: impl Iterator<Item = &'a ForumAuthor>) {
    for author in authors {
        ui.user_names
            .entry(author.user_id.clone())
            .or_insert_with(|| author.nickname.clone());
        ui.member_profiles
            .entry(author.user_id.clone())
            .or_insert_with(|| (author.account_id.clone(), author.avatar_url.clone()));
    }
}
