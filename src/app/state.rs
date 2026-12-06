use crate::ui;
use crate::ui::state::UiState;
use std::rc::Rc;
use vnox_client::audio::{AudioPipeline, PipelineConfig};
use vnox_client::crypto::identity;
use vnox_client::net::NetHandle;

pub struct AppState {
    pub(crate) audio_shutdown: Option<std::sync::Arc<std::sync::atomic::AtomicUsize>>,
    pub(crate) microphone_test: Option<vnox_client::audio::capture::monitor::MicrophoneTest>,
    pub(crate) device_refresh: ui::settings::devices::DeviceRefresh,
    pub(crate) webhooks: Option<Rc<ui::dialogs::webhooks::WebhookUi>>,
    pub(crate) connection_generation: u64,
    pub(crate) identity: identity::Identity,
    pub(crate) net: NetHandle,
    pub(crate) ui: UiState,
    pub(crate) audio: Option<AudioPipeline>,
    pub(crate) voice_channel: Option<String>,
    pub(crate) last_pipeline_config: Option<PipelineConfig>,
}
