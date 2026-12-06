//! Separate forum threads; all data and mutation acknowledgements come from Gateway.
use slint::ComponentHandle;

use crate::AppState;
use crate::proto::types::NetCommand;
use crate::proto::wire;
use crate::ui::slint::MainWindow;

use std::{cell::RefCell, rc::Rc};

use super::{request, select, send, visible};
fn perform(state: &Rc<RefCell<AppState>>, operation: wire::ForumOperation, offset: u32) {
    let mut s = state.borrow_mut();
    let net = s.net.clone();
    request(&mut s.ui, &net, operation, offset);
}

pub fn wire(window: &MainWindow, state: &Rc<RefCell<AppState>>) {
    {
        let state = state.clone();
        window
            .global::<crate::ui::slint::ChatState>()
            .on_forum_create(move || {
                let mut s = state.borrow_mut();
                if visible(&s.ui) {
                    s.ui.forum.create();
                }
            });
    }
    {
        let state = state.clone();
        window
            .global::<crate::ui::slint::ChatState>()
            .on_forum_cancel_create(move || {
                let mut s = state.borrow_mut();
                if !s.ui.forum.pending() {
                    s.ui.forum.creating = false;
                }
            });
    }
    {
        let state = state.clone();
        window
            .global::<crate::ui::slint::ChatState>()
            .on_forum_back(move || {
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
        window
            .global::<crate::ui::slint::ChatState>()
            .on_forum_refresh(move || {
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
        window
            .global::<crate::ui::slint::ChatState>()
            .on_forum_open_topic(move |id| {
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
        window
            .global::<crate::ui::slint::ChatState>()
            .on_forum_submit_topic(move || perform(&state, wire::ForumOperation::Create, 0));
    }
    {
        let state = state.clone();
        window
            .global::<crate::ui::slint::ChatState>()
            .on_forum_submit_reply(move || perform(&state, wire::ForumOperation::Reply, 0));
    }
    {
        let state = state.clone();
        window
            .global::<crate::ui::slint::ChatState>()
            .on_forum_load_more_topics(move || {
                let offset = state.borrow().ui.forum.topics_offset;
                if let Some(offset) = offset {
                    perform(&state, wire::ForumOperation::List, offset);
                }
            });
    }
    {
        let state = state.clone();
        window
            .global::<crate::ui::slint::ChatState>()
            .on_forum_load_more_replies(move || {
                let offset = state.borrow().ui.forum.posts_offset;
                if let Some(offset) = offset {
                    perform(&state, wire::ForumOperation::Open, offset);
                }
            });
    }
    {
        let state = state.clone();
        window
            .global::<crate::ui::slint::ChatState>()
            .on_forum_title_edited(move |value| {
                state.borrow_mut().ui.forum.edit_title(value.to_string())
            });
    }
    {
        let state = state.clone();
        window
            .global::<crate::ui::slint::ChatState>()
            .on_forum_body_edited(move |value| {
                state.borrow_mut().ui.forum.edit_body(value.to_string())
            });
    }
    {
        let state = state.clone();
        window
            .global::<crate::ui::slint::ChatState>()
            .on_forum_reply_edited(move |value| {
                state.borrow_mut().ui.forum.edit_reply(value.to_string())
            });
    }
}
