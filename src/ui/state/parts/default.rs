use std::collections::HashMap;

use crate::ui::state::models::default_bookmarks;
use crate::ui::state::types::{ConnState, UiState, VoiceUiState};

impl Default for UiState {
    fn default() -> Self {
        Self {
            olm_ready: None,
            olm_scope: None,
            olm_saved_drafts: HashMap::new(),
            olm_outbox: HashMap::new(),
            dm_error: None,
            olm_key_changes: HashMap::new(),
            olm_pending_store: None,
            central_account: None,
            appearance: crate::ui::appearance::AppearancePreferences::default(),
            conn: ConnState::Disconnected,
            connect_input: "185.176.94.38:7600".into(),
            bookmarks: default_bookmarks(),
            selected_bookmark: 0,
            status_msg: None,
            trust_prompt: None,
            forum: Default::default(),
            channels: Vec::new(),
            active_channel: None,
            messages: Default::default(),
            chat_input: String::new(),
            drafts: HashMap::new(),
            browsing_dms: false,
            last_home_dm_id: None,
            last_server_channels: HashMap::new(),
            showing_voice: false,
            voice_target: None,
            pending_voice_join: None,
            vault_enabled: false,
            scroll_bottom: false,
            voice: VoiceUiState::Off,
            voice_joined_at: None,
            member_profiles: Default::default(),
            user_names: Default::default(),
            rtt_ms: None,

            settings_open: false,

            mic_enabled: true,
            ptt_held: false,
            deafen: false,
            vad_mode: crate::ui::state::DEFAULT_VOICE_MODE,
            voice_bitrate: 64.0,
            packet_interval: 1,
            mic_device: 0,
            mic_device_id: String::new(),

            output_device: 0,
            output_device_id: String::new(),
            output_volume: 90.0,
            noise_suppress: false,
            mic_test_running: false,
            mic_test_level: 0.0,
            mic_test_error: None,
            sounds: Default::default(),
            device_lists: Default::default(),
            vad_mode_chosen: false,

            auto_reconnect: true,
            connection: Default::default(),
            embedded_central: None,
            invite_busy: false,
            invite_error: None,
            pending_admission_proof: None,

            guilds: Vec::new(),
            guild_members: HashMap::new(),
            active_guild_id: None,
            presences: Default::default(),
            friends: Vec::new(),
            pending_friend_requests: Vec::new(),
            blocked_users: Vec::new(),
            dm_conversations: Vec::new(),
            dm_messages: Default::default(),
            active_dm_id: None,
            new_dm_input: None,

            user_colors: HashMap::new(),

            private_mode: false,
            node_admin: false,
            node_settings_supported: false,
            channel_structure_supported: false,
            server_settings: Default::default(),
            collapsed_categories: Default::default(),
            channel_admin: Default::default(),

            typing_users: HashMap::new(),
            read_receipts: HashMap::new(),
            friends_tab: "all".into(),
            local_speaking: false,
            remote_speaking: false,
            last_remote_speaker_id: String::new(),
            last_voice_packet_ms: 0,

            replying_to_message: None,
            replying_to_sender: String::new(),
            replying_to_content: String::new(),
            editing_message_id: None,

            settings_passphrase_error: None,

            settings_export_output: None,
            settings_export_error: None,

            settings_import_error: None,
        }
    }
}
