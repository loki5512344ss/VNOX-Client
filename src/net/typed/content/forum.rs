//! LNEx v5 forum request, result and changed event bodies.
use super::Pending;
use crate::proto::{
    types::{ForumResult, NetCommand, NetEvent},
    v5::{self, client_frame::Body as Out, server_frame::Body as In},
};

pub(super) fn command_body(command: &NetCommand) -> Option<(Out, Pending)> {
    let NetCommand::ForumRequest(request) = command else {
        return None;
    };
    let body = Out::ManageForum(v5::ManageForum {
        operation: request.operation,
        channel_id: request.channel_id.clone(),
        topic_id: request.topic_id.clone(),
        title: request.title.clone(),
        content: request.content.clone(),
        offset: request.offset,
        limit: request.limit,
        message_id: request.message_id.clone(),
    });
    Some((
        body,
        Pending::ManageForum {
            request_id: request.request_id.clone(),
            operation: request.operation,
            channel_id: request.channel_id.clone(),
            topic_id: request.topic_id.clone(),
        },
    ))
}

pub(super) fn owns(kind: &Pending) -> bool {
    matches!(kind, Pending::ManageForum { .. })
}

pub(super) fn error_event(kind: &Pending, error: &v5::Error) -> Option<NetEvent> {
    let Pending::ManageForum {
        request_id,
        operation,
        channel_id,
        topic_id,
    } = kind
    else {
        return None;
    };
    Some(NetEvent::ForumResult(Box::new(ForumResult {
        request_id: request_id.clone(),
        operation: *operation,
        channel_id: channel_id.clone(),
        topic_id: topic_id.clone(),
        error_code: error.code as u32,
        error: error.message.clone(),
        ..Default::default()
    })))
}

pub(super) fn result_event(kind: &Pending, body: In) -> Option<Option<NetEvent>> {
    let Pending::ManageForum { request_id, .. } = kind else {
        return None;
    };
    let In::ManageForumResult(result) = body else {
        return None;
    };
    Some(Some(NetEvent::ForumResult(Box::new(ForumResult {
        request_id: request_id.clone(),
        operation: result.operation,
        channel_id: result.channel_id,
        topic_id: result.topic_id,
        topics: result.topics,
        posts: result.posts,
        has_more: result.has_more,
        error_code: 0,
        error: String::new(),
    }))))
}

pub(super) fn push_event(body: In) -> Option<NetEvent> {
    match body {
        In::ForumChangedEvent(event) => Some(NetEvent::ForumChanged(Box::new(event))),
        _ => None,
    }
}
