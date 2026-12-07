use crate::AppState;

pub(super) fn sync_controls(state: &mut AppState) {
    if let Some(pipeline) = state.audio.as_ref() {
        pipeline.sync_controls(vnox_client::audio::AudioSync {
            mic_enabled: state.ui.mic_enabled && !state.ui.deafen && !state.ui.mic_test_running,
            vad_mode: state.ui.vad_mode,
            vad_threshold: 15.0,
            input_volume: 100.0,
            ptt_held: state.ui.ptt_held,
            output_volume: if state.ui.deafen {
                0.0
            } else {
                state.ui.output_volume
            },
            jitter_size: 1,
            adaptive_buffer: true,
            voice_bitrate_kbps: state.ui.voice_bitrate,
            noise_suppress: state.ui.noise_suppress,
        });
        state.ui.local_speaking = pipeline.local_speaking();
        state.ui.remote_speaking = pipeline.remote_speaking(500);
    } else {
        state.ui.local_speaking = false;
        state.ui.remote_speaking = false;
    }
    if !state.ui.remote_speaking {
        state.ui.last_remote_speaker_id.clear();
    }
}
