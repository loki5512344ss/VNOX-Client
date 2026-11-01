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
mod account_presence_tests {
    #[test]
    fn account_row_remains_until_last_device_leaves_in_both_orders() {
        for reverse in [false, true] {
            let mut state = super::UiState::default();
            state
                .member_profiles
                .insert("device-a".into(), ("account".into(), String::new()));
            state
                .member_profiles
                .insert("device-b".into(), ("account".into(), String::new()));
            let mut devices = vec!["device-a".to_owned(), "device-b".to_owned()];
            assert_eq!(state.account_members(&devices).len(), 1);
            devices.remove(usize::from(reverse));
            assert_eq!(state.account_members(&devices).len(), 1);
            devices.clear();
            assert!(state.account_members(&devices).is_empty());
        }
    }
}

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
    }
}

#[cfg(test)]
mod avatar_profile_tests {
    #[test]
    fn central_own_profile_wins_and_logout_removes_own_remote_path() {
        let mut state = super::UiState::default();
        state.member_profiles.insert(
            "own-device".into(),
            ("account".into(), "/v1/avatars/stale".into()),
        );
        state.member_profiles.insert(
            "other-device".into(),
            ("other-account".into(), "/v1/avatars/other".into()),
        );
        state.central_account = Some(crate::net::account::AccountSummary {
            user_id: "account".into(),
            handle: "handle".into(),
            display_name: "Central Name".into(),
            avatar_url: Some("/v1/avatars/current".into()),
            profile_complete: true,
        });
        assert_eq!(
            state.avatar_path_for("own-device", "own-device").as_deref(),
            Some("/v1/avatars/current")
        );
        assert_eq!(
            state
                .avatar_path_for("other-device", "own-device")
                .as_deref(),
            Some("/v1/avatars/other")
        );
        state.central_account.as_mut().unwrap().avatar_url = None;
        assert_eq!(
            state.avatar_path_for("own-device", "own-device").as_deref(),
            Some("/v1/avatars/default-v2/account")
        );
        state.central_account = None;
        assert!(state.avatar_path_for("own-device", "own-device").is_none());
    }
}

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
mod refreshed_profile_tests {
    #[test]
    fn website_and_desktop_profile_results_update_own_ui_name_and_avatar() {
        let mut state = super::UiState::default();
        let mut user = crate::net::account::AccountSummary {
            user_id: "account".into(),
            handle: "handle".into(),
            display_name: "Old Name".into(),
            avatar_url: Some("/v1/avatars/old".into()),
            profile_complete: false,
        };
        state.apply_central_profile("device", user.clone());
        user.display_name = "Fresh Central Name".into();
        user.avatar_url = Some("/v1/avatars/fresh".into());
        state.apply_central_profile("device", user);
        assert_eq!(state.nick_for("device"), "Fresh Central Name");
        assert_eq!(
            state.avatar_path_for("device", "device").as_deref(),
            Some("/v1/avatars/fresh")
        );
        assert_eq!(state.member_profiles["device"].0, "account");
        state.central_account = None;
        assert!(state.avatar_path_for("device", "device").is_none());
    }
}

impl UiState {
    /// Apply signed gateway metadata without changing any channel/device subscription.
    pub fn apply_member_profile(&mut self, profile: crate::net::wire::ProfileUpdated) {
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
mod live_profile_tests {
    #[test]
    fn signed_profile_updates_existing_chat_voice_devices_without_duplicates() {
        let mut state = super::UiState::default();
        state.channels.push(super::Channel {
            id: "general".into(),
            name: "General".into(),
            kind: "text".into(),
            guild_id: None,
            parent_id: None,
            position: 0,
            members: vec!["device-a".into(), "device-b".into()],
        });
        for device in ["device-a", "device-b"] {
            state
                .member_profiles
                .insert(device.into(), ("account".into(), "/v1/avatars/old".into()));
            state.user_names.insert(device.into(), "Old Name".into());
        }
        let before = state.channels[0].members.clone();
        for device in ["device-a", "device-b"] {
            state.apply_member_profile(crate::net::wire::ProfileUpdated {
                user_id: device.into(),
                account_id: "account".into(),
                nickname: "New Name".into(),
                avatar_url: "/v1/avatars/new".into(),
                issued_at: 100,
            });
        }
        assert_eq!(state.channels[0].members, before);
        assert_eq!(state.account_members(&state.channels[0].members).len(), 1);
        assert_eq!(state.nick_for("device-a"), "New Name");
        assert_eq!(state.nick_for("device-b"), "New Name");
        assert_eq!(state.member_profiles["device-a"].1, "/v1/avatars/new");
    }
}
