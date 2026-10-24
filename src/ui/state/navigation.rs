use super::UiState;

impl UiState {
    fn conversation_key(&self) -> Option<String> {
        self.active_dm_id
            .as_ref()
            .map(|id| format!("dm:{id}"))
            .or_else(|| {
                self.active_channel
                    .as_ref()
                    .map(|id| format!("channel:{id}"))
            })
    }

    pub fn remember_draft(&mut self, text: String) {
        self.chat_input = text;
        if let Some(key) = self.conversation_key() {
            self.drafts.insert(key, self.chat_input.clone());
        }
    }

    fn save_draft(&mut self) {
        self.remember_draft(self.chat_input.clone());
    }

    fn restore_draft(&mut self) {
        self.chat_input = self
            .conversation_key()
            .and_then(|key| self.drafts.get(&key).cloned())
            .unwrap_or_default();
        self.replying_to_message = None;
        self.replying_to_sender.clear();
        self.replying_to_content.clear();
        self.editing_message_id = None;
    }

    pub fn select_text_channel(&mut self, channel_id: String) {
        self.save_draft();
        self.active_channel = Some(channel_id);
        self.active_dm_id = None;
        self.showing_voice = false;
        self.browsing_dms = false;
        self.restore_draft();
    }

    pub fn select_dm(&mut self, dm_id: String) {
        self.save_draft();
        self.active_dm_id = Some(dm_id);
        self.active_channel = None;
        self.showing_voice = false;
        self.browsing_dms = true;
        self.restore_draft();
    }

    pub fn clear_server_conversations(&mut self) {
        self.chat_input.clear();
        self.drafts.clear();
        self.messages.clear();
        self.dm_messages.clear();
        self.dm_conversations.clear();
        self.active_channel = None;
        self.active_dm_id = None;
        self.restore_draft();
    }

    pub fn select_friends(&mut self) {
        self.save_draft();
        self.active_dm_id = None;
        self.active_channel = None;
        self.showing_voice = false;
        self.browsing_dms = true;
        self.restore_draft();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn channel_and_dm_drafts_are_isolated_even_when_ids_match() {
        let mut state = UiState::default();
        state.select_text_channel("same-id".into());
        state.remember_draft("channel draft".into());
        state.select_dm("same-id".into());
        assert!(state.chat_input.is_empty());
        state.remember_draft("private draft".into());
        state.select_text_channel("same-id".into());
        assert_eq!(state.chat_input, "channel draft");
        state.select_dm("same-id".into());
        assert_eq!(state.chat_input, "private draft");
    }

    #[test]
    fn browsing_text_and_dm_preserves_voice_target() {
        let mut state = UiState {
            voice_target: Some("voice-room".into()),
            showing_voice: true,
            ..UiState::default()
        };
        state.select_text_channel("general".into());
        assert_eq!(state.voice_target.as_deref(), Some("voice-room"));
        assert!(!state.showing_voice);
        state.select_dm("dm-id".into());
        assert_eq!(state.voice_target.as_deref(), Some("voice-room"));
    }

    #[test]
    fn sending_clears_only_current_draft() {
        let mut state = UiState::default();
        state.select_text_channel("a".into());
        state.remember_draft("keep".into());
        state.select_text_channel("b".into());
        state.remember_draft("send".into());
        state.remember_draft(String::new());
        state.select_text_channel("a".into());
        assert_eq!(state.chat_input, "keep");
        state.select_text_channel("b".into());
        assert!(state.chat_input.is_empty());
    }
    #[test]
    fn leaving_server_does_not_expose_drafts_to_next_server() {
        let mut state = UiState::default();
        state.select_text_channel("general".into());
        state.remember_draft("private to server A".into());
        state.clear_server_conversations();
        state.select_text_channel("general".into());
        assert!(state.chat_input.is_empty());
        assert!(state.drafts.is_empty());
    }
}
