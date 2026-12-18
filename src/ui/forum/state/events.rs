use super::ForumState;
use crate::proto::types::{ForumChanged, ForumOperation, ForumPost, ForumResult, ForumTopic};
impl ForumState {
    pub fn result(&mut self, result: ForumResult) {
        let Some(pending) = self.pending.as_ref() else {
            return;
        };
        let request = &pending.request;
        if result.request_id != request.request_id
            || result.operation != request.operation
            || result.channel_id != request.channel_id
            || (!request.topic_id.is_empty() && result.topic_id != request.topic_id)
        {
            return;
        }
        let request = request.clone();
        self.pending = None;
        if result.error_code != 0 || !result.error.is_empty() {
            self.error = result.error.chars().take(500).collect();
            if self.error.is_empty() {
                self.error = "The server refused this forum request.".into();
            }
            return;
        }
        if result.topics.len() > 50
            || result.posts.len() > 100
            || result
                .topics
                .iter()
                .any(|t| t.channel_id != request.channel_id)
            || result.posts.iter().any(|p| {
                p.topic_id != result.topic_id
                    || p.message
                        .as_ref()
                        .is_none_or(|m| m.channel_id != request.channel_id)
            })
        {
            self.error = "The server returned an invalid forum response.".into();
            return;
        }
        let operation = ForumOperation::try_from(request.operation).ok();
        if matches!(
            operation,
            Some(ForumOperation::Create | ForumOperation::Reply)
        ) && !result.posts.iter().any(|p| {
            p.message
                .as_ref()
                .is_some_and(|m| m.message_id == request.message_id)
        }) {
            self.error = "The server did not acknowledge this forum message.".into();
            return;
        }
        self.error.clear();
        match operation {
            Some(ForumOperation::List) => {
                if request.offset == 0 {
                    self.topics.clear();
                }
                let count = result.topics.len() as u32;
                for topic in result.topics {
                    self.upsert_topic(topic);
                }
                self.topics_offset = next_offset(request.offset, count, result.has_more);
            }
            Some(ForumOperation::Open) => {
                let count = result.posts.len() as u32;
                if result.has_more
                    && let Some(last) = result.posts.iter().map(|p| p.ordinal).max()
                {
                    self.posts.retain(|p| p.ordinal <= last);
                }
                for topic in result.topics {
                    self.upsert_topic(topic);
                }
                for post in result.posts {
                    self.upsert_post(post);
                }
                self.posts_offset = next_offset(request.offset, count, result.has_more);
            }
            Some(ForumOperation::Create) => {
                self.creating = false;
                self.topic_id = Some(request.topic_id);
                self.title_draft.clear();
                self.body_draft.clear();
                self.topic_draft_id = None;
                self.first_message_id = None;
                self.posts.clear();
                self.posts_offset = None;
                for topic in result.topics {
                    self.upsert_topic(topic);
                }
                for post in result.posts {
                    self.upsert_post(post);
                }
            }
            Some(ForumOperation::Reply) => {
                self.reply_draft.clear();
                self.reply_message_id = None;
                for topic in result.topics {
                    self.upsert_topic(topic);
                }
                // When a thread is only partially loaded, do not insert a later reply ahead
                // of unseen posts: refresh/page through its chronological history instead.
                if self.posts_offset.is_none() {
                    for post in result.posts {
                        self.upsert_post(post);
                    }
                }
            }
            _ => (),
        }
    }

    pub fn changed(&mut self, event: ForumChanged) {
        if self.channel_id.as_deref() != Some(event.channel_id.as_str()) || !self.supported {
            return;
        }
        if let Some(topic) = event.topic
            && topic.channel_id == event.channel_id
        {
            self.upsert_topic(topic);
        }
        if self.posts_offset.is_none()
            && let Some(post) = event.post
            && self.topic_id.as_deref() == Some(post.topic_id.as_str())
            && post
                .message
                .as_ref()
                .is_some_and(|m| m.channel_id == event.channel_id)
        {
            self.upsert_post(post);
        }
    }

    fn upsert_topic(&mut self, topic: ForumTopic) {
        if let Some(current) = self
            .topics
            .iter_mut()
            .find(|t| t.topic_id == topic.topic_id)
        {
            if current.updated_at <= topic.updated_at {
                *current = topic;
            }
        } else {
            self.topics.push(topic);
        }
        self.topics.sort_by(|a, b| {
            b.updated_at
                .cmp(&a.updated_at)
                .then_with(|| a.topic_id.cmp(&b.topic_id))
        });
    }

    fn upsert_post(&mut self, post: ForumPost) {
        let Some(message) = &post.message else {
            return;
        };
        if !self.posts.iter().any(|p| {
            p.message
                .as_ref()
                .is_some_and(|m| m.message_id == message.message_id)
        }) {
            self.posts.push(post);
        }
        self.posts.sort_by_key(|post| post.ordinal);
    }
}
fn next_offset(offset: u32, count: u32, has_more: bool) -> Option<u32> {
    (has_more && count > 0 && offset.saturating_add(count) <= 100_000)
        .then_some(offset.saturating_add(count))
}
