use crate::ui::state::UiState;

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
        if self
            .active_dm_id
            .as_deref()
            .and_then(|id| id.strip_prefix("olm:"))
            .is_some_and(crate::ui::home::olm::canonical_account)
        {
            crate::ui::home::olm::cache_olm_drafts(self);
            if let Err(error) = crate::ui::home::send::persistence::save_drafts(self) {
                tracing::error!(%error, "could not persist encrypted composer draft");
                self.dm_error =
                    Some("Could not save your draft. Keep this window open and try again.".into());
                self.status_msg =
                    Some("Could not save your draft. Keep this window open and try again.".into());
            }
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
        self.last_server_channels
            .insert(self.active_guild_id.clone(), channel_id.clone());
        self.active_channel = Some(channel_id);
        self.active_dm_id = None;
        self.showing_voice = false;
        self.browsing_dms = false;
        self.restore_draft();
    }

    pub fn select_dm(&mut self, dm_id: String) {
        self.save_draft();
        self.last_home_dm_id = Some(dm_id.clone());
        if let Some(dm) = self
            .dm_conversations
            .iter_mut()
            .find(|dm| dm.dm_id == dm_id)
        {
            dm.unread_count = 0;
        }
        self.active_dm_id = Some(dm_id);
        self.active_channel = None;
        self.showing_voice = false;
        self.browsing_dms = true;
        self.restore_draft();
    }

    pub fn clear_server_conversations(&mut self) {
        self.guild_members.clear();
        self.save_draft();
        crate::ui::home::olm::cache_olm_drafts(self);
        self.chat_input.clear();
        self.drafts.clear();
        self.messages.clear();
        self.dm_messages.clear();
        self.dm_conversations.clear();
        self.active_channel = None;
        self.active_dm_id = None;
        self.last_home_dm_id = None;
        self.last_server_channels.clear();
        self.restore_draft();
    }

    pub fn select_friends(&mut self) {
        self.save_draft();
        self.last_home_dm_id = None;
        self.active_dm_id = None;
        self.active_channel = None;
        self.showing_voice = false;
        self.browsing_dms = true;
        self.restore_draft();
    }

    /// Return to the last Home view without changing voice membership.
    pub fn select_home(&mut self) {
        let remembered = self
            .last_home_dm_id
            .clone()
            .filter(|id| self.dm_conversations.iter().any(|dm| &dm.dm_id == id));
        if let Some(id) = remembered {
            self.select_dm(id);
        } else {
            self.select_friends();
        }
    }

    /// Select a community's remembered text/forum channel, with an exact-scope fallback.
    pub fn select_server(&mut self, guild_id: Option<String>) -> Option<String> {
        self.save_draft();
        self.active_guild_id = guild_id;
        let eligible = |channel: &&crate::ui::state::Channel| {
            channel.guild_id == self.active_guild_id
                && matches!(channel.kind.as_str(), "text" | "forum")
        };
        let destination = self
            .last_server_channels
            .get(&self.active_guild_id)
            .and_then(|id| {
                self.channels
                    .iter()
                    .filter(eligible)
                    .find(|ch| &ch.id == id)
            })
            .or_else(|| {
                self.channels
                    .iter()
                    .filter(eligible)
                    .find(|ch| ch.kind == "text")
            })
            .or_else(|| self.channels.iter().find(|ch| eligible(ch)))
            .map(|ch| ch.id.clone());
        if let Some(id) = &destination {
            self.select_text_channel(id.clone());
        } else {
            self.active_channel = None;
            self.active_dm_id = None;
            self.showing_voice = false;
            self.browsing_dms = false;
            self.restore_draft();
        }
        destination
    }
}

#[cfg(test)]
#[path = "../../../../tests/unit/ui/state/navigation/tests.rs"]
mod tests;
