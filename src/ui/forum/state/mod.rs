mod events;
use crate::proto::wire;
use std::time::{Duration, Instant};

const REQUEST_TIMEOUT: Duration = Duration::from_secs(20);

struct Pending {
    request: wire::ForumRequest,
    started: Instant,
}

/// View state belongs to one authenticated node session; mutations stay drafts until ACK.
#[derive(Default)]
pub struct ForumState {
    pub supported: bool,
    pub channel_id: Option<String>,
    pub joined: bool,
    pub topics: Vec<wire::ForumTopic>,
    pub posts: Vec<wire::ForumPost>,
    pub topic_id: Option<String>,
    pub creating: bool,
    pub title_draft: String,
    pub body_draft: String,
    pub reply_draft: String,
    pub error: String,
    pub topics_offset: Option<u32>,
    pub posts_offset: Option<u32>,
    pub waiting_join: Option<Instant>,
    topic_draft_id: Option<String>,
    first_message_id: Option<String>,
    reply_message_id: Option<String>,
    pending: Option<Pending>,
}
impl ForumState {
    pub fn suspend(&mut self) {
        self.supported = false;
        self.joined = false;
        self.pending = None;
        self.waiting_join = None;
    }
    pub fn with_support(supported: bool) -> Self {
        Self {
            supported,
            ..Default::default()
        }
    }
    pub fn edit_title(&mut self, value: String) {
        if !self.busy() && self.title_draft != value {
            self.title_draft = value;
            self.topic_draft_id = None;
            self.first_message_id = None;
        }
    }
    pub fn edit_body(&mut self, value: String) {
        if !self.busy() && self.body_draft != value {
            self.body_draft = value;
            self.topic_draft_id = None;
            self.first_message_id = None;
        }
    }
    pub fn edit_reply(&mut self, value: String) {
        if !self.busy() && self.reply_draft != value {
            self.reply_draft = value;
            self.reply_message_id = None;
        }
    }
    pub fn loading(&self) -> bool {
        self.waiting_join.is_some()
            || self
                .pending
                .as_ref()
                .is_some_and(|p| !crate::net::features::forum::is_mutation(&p.request))
    }
    pub fn busy(&self) -> bool {
        self.pending
            .as_ref()
            .is_some_and(|p| crate::net::features::forum::is_mutation(&p.request))
    }
    pub fn pending(&self) -> bool {
        self.pending.is_some() || self.waiting_join.is_some()
    }
    pub fn select(&mut self, channel: &str) {
        if self.channel_id.as_deref() != Some(channel) {
            *self = Self {
                supported: self.supported,
                ..Default::default()
            };
        }
        self.channel_id = Some(channel.to_owned());
        self.joined = false;
        self.waiting_join = Some(Instant::now());
        self.error.clear();
    }
    pub fn create(&mut self) {
        if self.pending() || !self.supported {
            return;
        }
        self.creating = true;
        self.topic_id = None;
        self.posts.clear();
        self.error.clear();
    }
    pub fn request(
        &mut self,
        operation: wire::ForumOperation,
        offset: u32,
    ) -> Option<wire::ForumRequest> {
        if !self.supported || !self.joined || self.pending() {
            return None;
        }
        let channel_id = self.channel_id.clone()?;
        let mut request = wire::ForumRequest {
            request_id: uuid::Uuid::new_v4().to_string(),
            channel_id,
            operation: operation as i32,
            offset,
            limit: if operation == wire::ForumOperation::List {
                20
            } else {
                50
            },
            ..Default::default()
        };
        match operation {
            wire::ForumOperation::List => (),
            wire::ForumOperation::Open => {
                request.topic_id = self.topic_id.clone()?;
                if offset == 0 {
                    self.posts.clear();
                    self.posts_offset = None;
                }
            }
            wire::ForumOperation::Create => {
                let title = self.title_draft.trim();
                let content = self.body_draft.trim();
                if !valid_title(title) || !valid_body(content) {
                    self.error = "Enter a title (1–160 characters) and a first message (1–16000 characters).".into();
                    return None;
                }
                request.topic_id = self
                    .topic_draft_id
                    .get_or_insert_with(|| uuid::Uuid::new_v4().to_string())
                    .clone();
                request.message_id = self
                    .first_message_id
                    .get_or_insert_with(|| uuid::Uuid::new_v4().to_string())
                    .clone();
                request.title = title.to_owned();
                request.content = content.to_owned();
            }
            wire::ForumOperation::Reply => {
                if !valid_body(self.reply_draft.trim()) {
                    self.error = "Enter a reply (1–16000 characters).".into();
                    return None;
                }
                request.topic_id = self.topic_id.clone()?;
                request.message_id = self
                    .reply_message_id
                    .get_or_insert_with(|| uuid::Uuid::new_v4().to_string())
                    .clone();
                request.content = self.reply_draft.trim().to_owned();
            }
            _ => return None,
        }
        self.error.clear();
        self.pending = Some(Pending {
            request: request.clone(),
            started: Instant::now(),
        });
        Some(request)
    }
    pub fn open(&mut self, id: &str) -> Option<wire::ForumRequest> {
        if self.pending() || !self.topics.iter().any(|topic| topic.topic_id == id) {
            return None;
        }
        self.topic_id = Some(id.to_owned());
        self.creating = false;
        self.posts.clear();
        self.reply_draft.clear();
        self.reply_message_id = None;
        self.posts_offset = None;
        self.request(wire::ForumOperation::Open, 0)
    }
    pub fn timeout(&mut self) {
        if self
            .waiting_join
            .is_some_and(|at| at.elapsed() >= REQUEST_TIMEOUT)
            || self
                .pending
                .as_ref()
                .is_some_and(|p| p.started.elapsed() >= REQUEST_TIMEOUT)
        {
            self.waiting_join = None;
            self.pending = None;
            self.error =
                "The forum request timed out. Your draft has been kept; refresh or retry.".into();
        }
    }
}
fn bidi_or_control(c: char) -> bool {
    c.is_control()
        || matches!(c, '\u{061c}'|'\u{200e}'|'\u{200f}'|'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}')
}

fn valid_title(value: &str) -> bool {
    !value.is_empty() && value.chars().count() <= 160 && !value.chars().any(bidi_or_control)
}

fn valid_body(value: &str) -> bool {
    !value.is_empty()
        && value.chars().count() <= 16000
        && value.len() <= 64 * 1024
        && !value
            .chars()
            .any(|c| bidi_or_control(c) && c != '\n' && c != '\t')
}
#[cfg(test)]
#[path = "../../../../tests/unit/ui__forum__state__tests.rs"]
mod tests;
