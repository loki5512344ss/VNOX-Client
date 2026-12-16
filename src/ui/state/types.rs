use std::collections::HashMap;
use std::time::Instant;

#[derive(Debug, Clone, PartialEq, Default)]
pub enum VoiceUiState {
    #[default]
    Off,
    Active {
        channel: String,
    },
    Error(String),
}

#[derive(Debug, Clone, PartialEq)]
pub enum ConnState {
    Disconnected,
    Connecting,
    Reconnecting {
        attempt: u32,
    },
    Connected {
        session_id: String,
        node_name: String,
    },
}

/// A pending server trust decision (first use or blocked fingerprint change).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrustPrompt {
    pub kind: TrustPromptKind,
    /// Trust store key, `host:port`.
    pub address: String,
    /// Lower-case hex value that was received.
    pub received: String,
    /// Lower-case hex value that was trusted before (changed fingerprint or identity).
    pub expected: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrustPromptKind {
    FirstUse,
    FingerprintChanged,
    IdentityChanged,
}

pub struct UiState {
    pub olm_ready: Option<(String, String)>,
    pub olm_scope: Option<(String, String)>,
    pub olm_saved_drafts: HashMap<(String, String, String), String>,
    pub olm_outbox: HashMap<String, super::dm::PendingDm>,
    pub dm_error: Option<String>,
    pub olm_key_changes: HashMap<
        String,
        (
            vnox_client::proto::devices::PublicDevice,
            vnox_client::proto::devices::PublicDevice,
        ),
    >,
    pub olm_pending_store: Option<vnox_client::crypto::pending::PendingStore>,
    pub central_account: Option<crate::net::account::AccountSummary>,
    pub appearance: crate::ui::appearance::AppearancePreferences,
    pub conn: ConnState,
    pub connect_input: String,
    pub bookmarks: Vec<super::NodeBookmark>,
    pub selected_bookmark: usize,
    pub status_msg: Option<crate::ui::i18n::Message>,
    pub trust_prompt: Option<TrustPrompt>,

    pub forum: crate::ui::forum::ForumState,
    pub channels: Vec<super::Channel>,
    pub active_channel: Option<String>,
    pub messages: HashMap<String, Vec<super::ChatMessage>>,
    pub chat_input: String,
    pub drafts: HashMap<String, String>,
    pub browsing_dms: bool,
    pub last_home_dm_id: Option<String>,
    pub last_server_channels: HashMap<Option<String>, String>,
    pub showing_voice: bool,
    pub voice_target: Option<String>,
    /// Voice room whose join was requested and not yet acknowledged. The current session, if
    /// any, keeps running and keeps being shown until the server answers.
    pub pending_voice_join: Option<String>,
    pub vault_enabled: bool,
    pub scroll_bottom: bool,

    pub voice: VoiceUiState,
    pub voice_joined_at: Option<Instant>,

    pub member_profiles: HashMap<String, (String, String)>,
    pub user_names: HashMap<String, String>,
    pub rtt_ms: Option<u32>,

    pub settings_open: bool,

    pub mic_enabled: bool,
    pub ptt_held: bool,
    pub deafen: bool,
    pub vad_mode: usize,
    pub voice_bitrate: f32,
    pub packet_interval: usize,
    /// Picker position of the microphone (0 is the system default).
    pub mic_device: usize,
    /// Persisted microphone id; empty is the system default.
    pub mic_device_id: String,

    /// Picker position of the output device (0 is the system default).
    pub output_device: usize,
    /// Persisted output device id; empty is the system default.
    pub output_device_id: String,
    pub output_volume: f32,
    pub noise_suppress: bool,
    pub mic_test_running: bool,
    pub mic_test_level: f32,
    pub mic_test_error: Option<String>,
    pub sounds: vnox_client::audio::sounds::SoundSettings,
    /// Devices behind the picker positions, as of the last enumeration.
    pub device_lists: vnox_client::audio::DeviceLists,
    /// True once the person picked a voice input mode themselves.
    pub vad_mode_chosen: bool,

    pub auto_reconnect: bool,
    pub connection: crate::ui::dialogs::connect::Preferences,

    /// Embedded Central capability advertised by the current/last node; None until a session
    /// reported it. External-mode nodes hide the invite UI once known.
    pub embedded_central: Option<bool>,
    /// True while a pre-auth invite bind is in flight.
    pub invite_busy: bool,
    /// Localized invite rejection shown on the connect screen.
    pub invite_error: Option<String>,
    /// Central account proof from a successful invite bind, attached to the next connect.
    pub pending_admission_proof: Option<Vec<u8>>,

    pub private_mode: bool,
    pub node_admin: bool,
    pub node_settings_supported: bool,
    pub channel_structure_supported: bool,
    pub server_settings: crate::ui::dialogs::server::settings::ServerSettingsState,
    pub collapsed_categories: std::collections::HashSet<String>,
    pub channel_admin: crate::ui::dialogs::server::channels::AdminState,

    pub guilds: Vec<super::GuildState>,
    pub guild_members: HashMap<String, Vec<crate::proto::payloads::GuildMemberInfoPayload>>,
    pub active_guild_id: Option<String>,

    pub presences: HashMap<String, crate::proto::types::PresenceInfo>,

    pub friends: Vec<super::FriendState>,
    pub pending_friend_requests: Vec<super::FriendState>,
    pub blocked_users: Vec<String>,

    pub dm_conversations: Vec<super::DmConversation>,
    pub dm_messages: HashMap<String, Vec<super::ChatMessage>>,
    pub active_dm_id: Option<String>,
    pub new_dm_input: Option<String>,

    pub user_colors: HashMap<String, String>,

    pub typing_users: HashMap<String, Vec<(String, Instant)>>,

    pub read_receipts: HashMap<String, HashMap<String, String>>,

    pub friends_tab: String,

    pub local_speaking: bool,
    pub remote_speaking: bool,
    pub last_remote_speaker_id: String,
    pub last_voice_packet_ms: u64,

    pub replying_to_message: Option<String>,
    pub replying_to_sender: String,
    pub replying_to_content: String,
    pub editing_message_id: Option<String>,

    pub settings_passphrase_error: Option<crate::ui::i18n::Message>,

    pub settings_export_output: Option<String>,
    pub settings_export_error: Option<crate::ui::i18n::Message>,

    pub settings_import_error: Option<crate::ui::i18n::Message>,
}
