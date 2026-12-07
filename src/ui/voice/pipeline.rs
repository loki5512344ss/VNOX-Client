use crate::AppState;
use crate::ui::state::{ConnState, VoiceUiState};
use vnox_client::audio::PipelineConfig;
use vnox_client::proto::types::NetCommand;
pub(in crate::ui) fn pipeline_config(channel_id: &str, state: &AppState) -> PipelineConfig {
    PipelineConfig {
        channel_key: vnox_client::net::features::voice::channel_key(channel_id),
        mic_device_id: state.ui.mic_device_id.clone(),
        output_device_id: state.ui.output_device_id.clone(),
        voice_bitrate_kbps: state.ui.voice_bitrate,
        packet_interval: state.ui.packet_interval,
    }
}

pub(in crate::ui) fn start_voice(state: &mut AppState, channel_id: &str) {
    if state
        .audio_shutdown
        .as_ref()
        .is_some_and(|workers| workers.load(std::sync::atomic::Ordering::Acquire) != 0)
    {
        return;
    }
    let cfg = pipeline_config(channel_id, state);
    if matches!(state.ui.voice, VoiceUiState::Error(_))
        && state.last_pipeline_config.as_ref() == Some(&cfg)
    {
        return;
    }
    if state.voice_channel.as_deref() == Some(channel_id)
        && state.audio.is_some()
        && state.last_pipeline_config.as_ref() == Some(&cfg)
    {
        return;
    }
    if let Some(audio) = state.audio.take() {
        state.audio_shutdown = Some(audio.shutdown_signal());
        state.voice_channel = None;
        return;
    }
    match vnox_client::audio::start(cfg.clone()) {
        Ok(pipeline) => {
            tracing::info!("voice active on channel {channel_id}");
            let newly_joined = !matches!(&state.ui.voice,
                VoiceUiState::Active { channel } if channel == channel_id);
            state.audio = Some(pipeline);
            state.voice_channel = Some(channel_id.to_string());
            state.last_pipeline_config = Some(cfg);
            state.ui.voice = VoiceUiState::Active {
                channel: channel_id.to_string(),
            };
            if state.ui.voice_joined_at.is_none() {
                state.ui.voice_joined_at = Some(std::time::Instant::now());
            }
            state.ui.status_msg = None;
            if newly_joined {
                crate::ui::platform::sounds::play(
                    state,
                    vnox_client::audio::sounds::SoundEvent::VoiceJoined,
                );
            }
        }
        Err(e) => {
            tracing::warn!("audio start failed: {e}");
            state.voice_channel = None;
            state.last_pipeline_config = Some(cfg);
            state.ui.voice = VoiceUiState::Error(e.to_string());
            state.ui.status_msg = Some(crate::ui::i18n::Message::with(
                "Microphone error: {e}",
                vec![("e", e.to_string())],
            ));
        }
    }
}

pub(crate) fn stop_voice(state: &mut AppState) {
    if let Some(audio) = state.audio.take() {
        state.audio_shutdown = Some(audio.shutdown_signal());
    }
    state.voice_channel = None;
    state.last_pipeline_config = None;
    state.ui.voice = VoiceUiState::Off;
    state.ui.voice_joined_at = None;
}

pub(in crate::ui) fn sync_voice_audio(state: &mut AppState) {
    if state
        .audio_shutdown
        .as_ref()
        .is_some_and(|workers| workers.load(std::sync::atomic::Ordering::Acquire) != 0)
    {
        return;
    }
    if state.microphone_test.is_some() {
        return;
    }
    if !matches!(state.ui.conn, ConnState::Connected { .. }) {
        stop_voice(state);
        return;
    }
    let active_voice = state.ui.voice_target.clone();
    if pipeline_should_stop(
        active_voice.as_deref(),
        state.audio.as_ref().and(state.voice_channel.as_deref()),
    ) {
        stop_voice(state);
    }
    match active_voice {
        Some(id) => start_voice(state, &id),
        // No target (room deleted, revoked, left): the capture pipeline must not outlive it,
        // whatever a pending join is waiting for.
        None => stop_voice(state),
    }
}

pub(in crate::ui) fn flush_encoded_voice(state: &mut AppState) {
    let Some(pipeline) = state.audio.as_ref() else {
        return;
    };
    while let Some(frame) = pipeline.poll_encoded() {
        let net = state.net.clone();
        tokio::spawn(async move {
            net.send(NetCommand::SendVoice {
                channel_id: frame.channel_id,
                voice_seq: frame.voice_seq,
                timestamp: frame.timestamp,
                opus_data: frame.data,
            })
            .await;
        });
    }
}

/// A live capture pipeline must belong to the room the client is currently targeting. When the
/// target disappears (room deleted, access revoked) or moves elsewhere, the microphone stops
/// immediately, independent of what a pending join is waiting for.
pub(in crate::ui) fn pipeline_should_stop(
    target: Option<&str>,
    live_channel: Option<&str>,
) -> bool {
    live_channel.is_some() && live_channel != target
}

#[cfg(test)]
#[path = "../../../tests/unit/ui/update/voice_pipeline_tests/tests.rs"]
mod voice_pipeline_tests;
