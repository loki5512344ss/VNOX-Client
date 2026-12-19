use super::{ForumState, Instant, REQUEST_TIMEOUT};
use crate::proto::types::{
    ForumChanged, ForumOperation, ForumPost, ForumRequest, ForumResult, ForumTopic,
};

fn ready() -> ForumState {
    ForumState {
        supported: true,
        joined: true,
        channel_id: Some("forum".into()),
        ..Default::default()
    }
}
fn topic(id: &str) -> ForumTopic {
    ForumTopic {
        topic_id: id.into(),
        channel_id: "forum".into(),
        title: "A real topic".into(),
        ..Default::default()
    }
}
fn post(id: &str, topic: &str, ordinal: u64) -> ForumPost {
    ForumPost {
        topic_id: topic.into(),
        ordinal,
        message: Some(crate::proto::v5::ForumMessage {
            message_id: id.into(),
            channel_id: "forum".into(),
            content: "A real reply".into(),
            timestamp: 1000,
            ..Default::default()
        }),
        ..Default::default()
    }
}
fn response(request: &ForumRequest) -> ForumResult {
    ForumResult {
        request_id: request.request_id.clone(),
        operation: request.operation,
        channel_id: request.channel_id.clone(),
        topic_id: request.topic_id.clone(),
        ..Default::default()
    }
}
#[test]
fn old_server_or_unacknowledged_join_cannot_prepare_forum_packets() {
    let mut state = ready();
    state.supported = false;
    assert!(state.request(ForumOperation::List, 0).is_none());
    state.supported = true;
    state.joined = false;
    assert!(state.request(ForumOperation::List, 0).is_none());
}
#[test]
fn failed_create_keeps_draft_and_stable_mutation_ids_until_matching_ack() {
    let mut state = ready();
    state.create();
    state.edit_title("Topic".into());
    state.edit_body("Opening post".into());
    let first = state.request(ForumOperation::Create, 0).unwrap();
    assert!(state.topic_id.is_none());
    assert_eq!(state.title_draft, "Topic");
    let mut denied = response(&first);
    denied.error_code = 5;
    denied.error = "Permission denied".into();
    state.result(denied);
    assert_eq!(state.body_draft, "Opening post");
    assert!(!state.busy());
    let retry = state.request(ForumOperation::Create, 0).unwrap();
    assert_ne!(first.request_id, retry.request_id);
    assert_eq!(first.topic_id, retry.topic_id);
    assert_eq!(first.message_id, retry.message_id);
    let mut stale = response(&first);
    stale.topics = vec![topic(&first.topic_id)];
    stale.posts = vec![post(&first.message_id, &first.topic_id, 1)];
    state.result(stale);
    assert!(state.busy());
    assert_eq!(state.title_draft, "Topic");
    let mut accepted = response(&retry);
    accepted.topics = vec![topic(&retry.topic_id)];
    accepted.posts = vec![post(&retry.message_id, &retry.topic_id, 1)];
    state.result(accepted);
    assert_eq!(state.topic_id.as_deref(), Some(retry.topic_id.as_str()));
    assert_eq!(state.posts.len(), 1);
    assert!(state.title_draft.is_empty());
    assert!(state.body_draft.is_empty());
    assert!(!state.creating);
}
#[test]
fn changing_failed_draft_allocates_new_object_ids_and_stale_node_results_are_ignored() {
    let mut state = ready();
    state.edit_title("Topic".into());
    state.edit_body("First".into());
    let old = state.request(ForumOperation::Create, 0).unwrap();
    let mut failed = response(&old);
    failed.error = "Denied".into();
    state.result(failed);
    state.edit_body("Changed".into());
    let new = state.request(ForumOperation::Create, 0).unwrap();
    assert_ne!(old.topic_id, new.topic_id);
    assert_ne!(old.message_id, new.message_id);
    state.select("different-forum");
    state.result(response(&new));
    assert!(state.topics.is_empty());
    assert!(state.posts.is_empty());
    assert_eq!(state.channel_id.as_deref(), Some("different-forum"));
}
#[test]
fn pagination_uses_actual_byte_bounded_page_size_and_posts_sort_by_ordinal() {
    let mut state = ready();
    state.topics.push(topic("topic"));
    let request = state.open("topic").unwrap();
    assert_eq!(request.limit, 50);
    let mut result = response(&request);
    result.topics = vec![topic("topic")];
    result.posts = vec![post("two", "topic", 2), post("one", "topic", 1)];
    result.has_more = true;
    state.result(result);
    assert_eq!(state.posts_offset, Some(2));
    assert_eq!(
        state.posts.iter().map(|p| p.ordinal).collect::<Vec<_>>(),
        vec![1, 2]
    );
    let request = state
        .request(ForumOperation::Open, state.posts_offset.unwrap())
        .unwrap();
    assert_eq!(request.offset, 2);
    let mut last = response(&request);
    last.posts = vec![post("three", "topic", 3)];
    state.result(last);
    assert!(state.posts_offset.is_none());
    assert_eq!(state.posts.len(), 3);
}
#[test]
fn changed_ack_and_page_overlap_deduplicate_even_with_equal_millisecond_timestamps() {
    let mut state = ready();
    state.topics.push(topic("topic"));
    state.topic_id = Some("topic".into());
    state.posts.push(post("first", "topic", 1));
    state.edit_reply("Own reply".into());
    let request = state.request(ForumOperation::Reply, 0).unwrap();
    state.changed(ForumChanged {
        channel_id: "forum".into(),
        topic: Some(topic("topic")),
        post: Some(post("third", "topic", 3)),
    });
    let mut result = response(&request);
    result.topics = vec![topic("topic")];
    result.posts = vec![post(&request.message_id, "topic", 2)];
    state.result(result);
    state.changed(ForumChanged {
        channel_id: "forum".into(),
        topic: Some(topic("topic")),
        post: Some(post(&request.message_id, "topic", 2)),
    });
    assert_eq!(
        state.posts.iter().map(|p| p.ordinal).collect::<Vec<_>>(),
        vec![1, 2, 3]
    );
    assert!(state.reply_draft.is_empty());
}
#[test]
fn timeout_keeps_text_and_retry_ids_and_invalid_reply_ack_cannot_clear_input() {
    let mut state = ready();
    state.topic_id = Some("topic".into());
    state.edit_reply("Keep this".into());
    let request = state.request(ForumOperation::Reply, 0).unwrap();
    state.pending.as_mut().unwrap().started = Instant::now() - REQUEST_TIMEOUT;
    state.timeout();
    assert_eq!(state.reply_draft, "Keep this");
    assert!(!state.error.is_empty());
    let retry = state.request(ForumOperation::Reply, 0).unwrap();
    assert_eq!(request.message_id, retry.message_id);
    state.result(response(&retry));
    assert_eq!(state.reply_draft, "Keep this");
    assert!(!state.error.is_empty());
}
#[test]
fn forum_error_sources_have_russian_translations() {
    use crate::ui::i18n::{Language, text_in};
    for source in [
        "Enter a title (1–160 characters) and a first message (1–16000 characters).",
        "Enter a reply (1–16000 characters).",
        "The forum request timed out. Your draft has been kept; refresh or retry.",
        "The server refused this forum request.",
        "The server returned an invalid forum response.",
        "The server did not acknowledge this forum message.",
    ] {
        assert_ne!(text_in(Language::Russian, source), source, "{source}");
    }
}
