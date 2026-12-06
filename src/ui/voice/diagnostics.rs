use crate::AppState;
use crate::ui::state::VoiceUiState;
use vnox_client::audio::AudioStage;
/// Surfaces capture and playback failures instead of leaving a "connected" room that is mute.
pub(in crate::ui) fn report_audio_issues(state: &mut AppState) {
    let Some(pipeline) = state.audio.as_ref() else {
        return;
    };
    let issues = pipeline.take_issues();
    let dead = pipeline.is_dead();
    for issue in issues {
        let message = match issue.stage {
            AudioStage::Capture => {
                crate::ui::i18n::Message::with("Microphone error: {e}", vec![("e", issue.message)])
            }
            AudioStage::Playback => crate::ui::i18n::Message::with(
                "Audio output error: {e}",
                vec![("e", issue.message)],
            ),
        };
        state.ui.status_msg = Some(message);
        crate::ui::platform::sounds::play(state, vnox_client::audio::sounds::SoundEvent::Error);
    }
    if dead {
        let reason = state
            .ui
            .status_msg
            .as_ref()
            .map(ToString::to_string)
            .unwrap_or_default();
        state.audio = None;
        state.voice_channel = None;
        state.ui.voice = VoiceUiState::Error(reason);
    }
}

/// Logs signal counters every ten seconds while a voice room is active, so a bug report can
/// tell whether the signal stopped at the microphone, the network or the speaker.
pub(in crate::ui) fn log_audio_stats(state: &AppState) {
    thread_local! {
        static LAST: std::cell::Cell<Option<std::time::Instant>> = const { std::cell::Cell::new(None) };
    }
    let due = LAST.with(|last| {
        let due = last
            .get()
            .is_none_or(|t| t.elapsed() >= std::time::Duration::from_secs(10));
        if due {
            last.set(Some(std::time::Instant::now()));
        }
        due
    });
    if !due {
        return;
    }
    if let Some(pipeline) = state.audio.as_ref() {
        let stats = pipeline.stats();
        tracing::info!(
            captured = stats.captured_frames,
            sent = stats.transmitted_frames,
            received = stats.received_packets,
            decoded = stats.decoded_frames,
            input_peak = stats.input_peak,
            "voice audio stats"
        );
    }
}
