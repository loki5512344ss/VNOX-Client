mod default;
mod models;
mod navigation;
mod types;
mod voice;

pub use models::{Channel, ChatMessage, DmConversation, FriendState, GuildState, NodeBookmark};
pub use types::{ConnState, TrustPrompt, TrustPromptKind, UiState, VoiceUiState};
pub use voice::VoiceStatus;

use models::bookmark_label_from_address;

/// Voice input mode of a fresh profile: 0 push to talk, 1 voice activation, 2 open microphone.
pub const DEFAULT_VOICE_MODE: usize = 1;

impl UiState {
    pub fn remove_bookmark(&mut self, index: usize) {
        if index < self.bookmarks.len() {
            self.bookmarks.remove(index);
            if self.selected_bookmark >= self.bookmarks.len() && !self.bookmarks.is_empty() {
                self.selected_bookmark = self.bookmarks.len() - 1;
            }
        }
    }

    pub fn add_bookmark_from_input(&mut self) -> bool {
        let address = self.connect_input.trim().to_string();
        if address.is_empty() || self.bookmarks.iter().any(|b| b.address == address) {
            return false;
        }
        let label = bookmark_label_from_address(&address);
        self.bookmarks.push(NodeBookmark { label, address });
        self.selected_bookmark = self.bookmarks.len().saturating_sub(1);
        true
    }

    pub fn nick_for<'a>(&'a self, sender_id: &'a str) -> &'a str {
        self.user_names
            .get(sender_id)
            .map(|s| s.as_str())
            .unwrap_or(sender_id)
    }
}
