pub mod dm;
mod models;
mod parts;
mod types;

pub use models::{Channel, ChatMessage, DmConversation, FriendState, GuildState, NodeBookmark};
pub use parts::VoiceStatus;
pub use types::{ConnState, TrustPrompt, TrustPromptKind, UiState, VoiceUiState};

use models::bookmark_label_from_address;

/// Voice input mode of a fresh profile: 0 push to talk, 1 voice activation, 2 open microphone.
pub const DEFAULT_VOICE_MODE: usize = 1;

impl UiState {
    /// Resolve the primary role within one community, including device-to-account identity.
    pub fn primary_role(&self, guild: Option<&str>, user: &str) -> &str {
        let account = self
            .member_profiles
            .get(user)
            .map(|p| p.0.as_str())
            .unwrap_or(user);
        guild
            .and_then(|id| self.guild_members.get(id))
            .and_then(|members| {
                members
                    .iter()
                    .find(|m| m.user_id == user || m.user_id == account)
            })
            .map_or("", |member| member.role_name.as_str())
    }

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

impl UiState {
    /// Account rows retain all device subscriptions internally for voice and leave events.
    pub fn account_members<'a>(&self, devices: &'a [String]) -> Vec<&'a String> {
        let mut accounts = std::collections::HashSet::new();
        devices
            .iter()
            .filter(|device| {
                let account = self
                    .member_profiles
                    .get(*device)
                    .map(|profile| {
                        if profile.0.is_empty() {
                            (*device).clone()
                        } else {
                            profile.0.clone()
                        }
                    })
                    .unwrap_or_else(|| (*device).clone());
                accounts.insert(account)
            })
            .collect()
    }
}
#[cfg(test)]
#[path = "../../../tests/unit/ui/state/mod/account_presence_tests.rs"]
mod account_presence_tests;

#[cfg(test)]
#[path = "../../../tests/unit/ui/state/guild_members/tests.rs"]
mod guild_member_tests;

impl UiState {
    pub fn avatar_path_for(&self, device: &str, own_device: &str) -> Option<String> {
        if device == own_device {
            if let Some(account) = &self.central_account {
                return Some(
                    account
                        .avatar_url
                        .clone()
                        .unwrap_or_else(|| format!("/v1/avatars/default-v2/{}", account.user_id)),
                );
            }
            return None;
        }
        self.member_profiles
            .get(device)
            .map(|profile| profile.1.clone())
            .or_else(|| {
                self.central_account
                    .as_ref()
                    .filter(|account| account.user_id == device)
                    .map(|account| {
                        account.avatar_url.clone().unwrap_or_else(|| {
                            format!("/v1/avatars/default-v2/{}", account.user_id)
                        })
                    })
            })
            .or_else(|| {
                self.member_profiles
                    .iter()
                    .filter(|(_, profile)| profile.0 == device)
                    .min_by_key(|(id, _)| *id)
                    .map(|(_, profile)| profile.1.clone())
            })
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/ui/state/mod/avatar_profile_tests.rs"]
mod avatar_profile_tests;

impl UiState {
    /// Update account-backed own labels and avatar lookup without changing device identity.
    pub fn apply_central_profile(
        &mut self,
        device: &str,
        user: crate::net::account::AccountSummary,
    ) {
        self.user_names
            .insert(device.to_owned(), user.display_name.clone());
        self.member_profiles.insert(
            device.to_owned(),
            (
                user.user_id.clone(),
                user.avatar_url
                    .clone()
                    .unwrap_or_else(|| format!("/v1/avatars/default-v2/{}", user.user_id)),
            ),
        );
        self.central_account = Some(user);
    }
}
#[cfg(test)]
#[path = "../../../tests/unit/ui/state/mod/refreshed_profile_tests.rs"]
mod refreshed_profile_tests;

impl UiState {
    /// Apply signed gateway metadata without changing any channel/device subscription.
    pub fn apply_member_profile(&mut self, profile: crate::proto::types::ProfileUpdated) {
        if !profile.nickname.trim().is_empty() {
            self.user_names
                .insert(profile.account_id.clone(), profile.nickname.clone());
            for conversation in &mut self.dm_conversations {
                if conversation.other_account_id == profile.account_id {
                    conversation.other_nickname.clone_from(&profile.nickname);
                }
            }
        }
        for (device, (account, avatar)) in &mut self.member_profiles {
            if account == &profile.account_id {
                self.user_names
                    .insert(device.clone(), profile.nickname.clone());
                *avatar = profile.avatar_url.clone();
            }
        }
        self.user_names
            .insert(profile.user_id.clone(), profile.nickname.clone());
        self.member_profiles.insert(
            profile.user_id,
            (profile.account_id.clone(), profile.avatar_url.clone()),
        );
        if let Some(own) = self.central_account.as_mut()
            && own.user_id == profile.account_id
        {
            own.display_name = profile.nickname;
            own.avatar_url = Some(profile.avatar_url);
        }
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/ui/state/mod/live_profile_tests.rs"]
mod live_profile_tests;
