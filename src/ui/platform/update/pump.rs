use super::dispatch::process_net_event;
use crate::AppState;
use crate::ui::home::olm::{process_olm_event, reset_olm_connection};
use crate::ui::state::{ConnState, VoiceUiState};
use crate::ui::voice::{
    diagnostics::{log_audio_stats, report_audio_issues},
    pipeline::{flush_encoded_voice, sync_voice_audio},
};
use vnox_client::audio::IncomingVoice;
use vnox_client::proto::types::{NetCommand, NetEvent};
pub fn process_net_events(state: &mut AppState) {
    crate::ui::forum::tick(&mut state.ui);
    crate::ui::dialogs::server::channels::tick(&mut state.ui);
    crate::ui::dialogs::server::settings::tick(&mut state.ui);
    while let Some(event) = state.net.try_recv() {
        if let NetEvent::Connected {
            gateway, restored, ..
        } = &event
            && !crate::ui::dialogs::connect::accepts_connected(&state.ui, gateway, *restored)
        {
            continue;
        }
        process_olm_event(&mut state.ui, &event);
        if matches!(event, NetEvent::OlmReady { .. }) {
            let commands = crate::ui::home::send::resume(&mut state.ui);
            let net = state.net.clone();
            tokio::spawn(async move {
                for command in commands {
                    net.send(command).await;
                }
            });
        }
        state
            .ui
            .connection
            .feedback
            .observe(&event, std::time::Instant::now());
        crate::ui::dialogs::server::channels::receive(&mut state.ui, &event);
        crate::ui::dialogs::server::settings::receive(&mut state.ui, &event);
        if let Some(sound) = crate::ui::platform::sounds::sound_for_event(
            &state.ui,
            &state.identity.pubkey_hex,
            &state.identity.nickname,
            &event,
        ) {
            crate::ui::platform::sounds::play(state, sound);
        }
        crate::ui::forum::observe(&mut state.ui, &state.net, &event);
        match event {
            NetEvent::ForumResult(result) => crate::ui::forum::result(&mut state.ui, *result),
            NetEvent::ForumChanged(event) => crate::ui::forum::changed(&mut state.ui, *event),
            NetEvent::NodeSettingsResult { .. } => {}
            NetEvent::AccountRequired => {
                state.ui.connection.authentication_required = true;
            }
            NetEvent::AttachmentResult(result) => crate::ui::chat::media::runtime::receive(result),
            NetEvent::VoiceRevoked { channel_id } => {
                let active = state.voice_channel.as_deref() == Some(channel_id.as_str())
                    || state.ui.voice_target.as_deref() == Some(channel_id.as_str());
                state.ui.revoke_voice_room(&channel_id);
                if active {
                    state.ui.voice = VoiceUiState::Off;
                    state.ui.voice_target = None;
                    state.voice_channel = None;
                    state.audio = None;
                    state.last_pipeline_config = None;
                }
            }

            NetEvent::MediaEvent(event) => crate::ui::voice::share::on_event(event),
            NetEvent::WebhookResult(result) => {
                if let Some(ui) = &state.webhooks {
                    ui.receive_result(&result.request_id, result.hook, result.secret);
                }
            }
            NetEvent::WebhookList(result) => {
                if let Some(ui) = &state.webhooks {
                    ui.receive_list(&result.request_id, result.hooks);
                }
            }
            NetEvent::WebhookError(result) => {
                if let Some(ui) = &state.webhooks {
                    ui.receive_error(&result.request_id, result.code);
                }
            }

            NetEvent::Connected {
                session_id,
                node_name,
                restored,
                private_mode,
                node_admin,
                node_settings,
                channel_structure,
                forums,
                ..
            } => {
                // Scope changes are cleared by begin_olm_scope; a fresh server session
                // for the same scope must retain local conversation history.
                reset_olm_connection(&mut state.ui, true);
                crate::ui::dialogs::connect::connected(state);
                state.connection_generation = state.connection_generation.wrapping_add(1);
                state.ui.conn = ConnState::Connected {
                    session_id,
                    node_name: node_name.clone(),
                };
                state.ui.private_mode = private_mode;
                state.ui.node_admin = node_admin;
                state.ui.node_settings_supported = node_settings;
                state.ui.channel_structure_supported = channel_structure;
                state.ui.forum.supported = forums;
                if restored {
                    state.ui.status_msg = Some("Reconnected".into());
                    let text_channel = state.ui.active_channel.clone();
                    let voice_channel = state.ui.voice_target.clone();
                    let net = state.net.clone();
                    tokio::spawn(async move {
                        if let Some(channel_id) = text_channel {
                            net.send(NetCommand::JoinChannel { channel_id }).await;
                        }
                        if let Some(channel_id) = voice_channel {
                            net.send(NetCommand::JoinChannel { channel_id }).await;
                        }
                    });
                } else {
                    state.ui.status_msg = None;
                    let net = state.net.clone();
                    tokio::spawn(async move {
                        net.send(NetCommand::ChannelList).await;
                        net.send(NetCommand::GuildList).await;
                        net.send(NetCommand::FriendList).await;
                        net.send(NetCommand::BlockList).await;
                    });
                }
            }
            NetEvent::TrustProblem(problem) => {
                use crate::ui::state::{TrustPrompt, TrustPromptKind};
                use vnox_client::net::trust::TrustProblem;
                state.ui.trust_prompt = Some(match problem {
                    TrustProblem::Untrusted {
                        address,
                        fingerprint,
                    } => TrustPrompt {
                        kind: TrustPromptKind::FirstUse,
                        address,
                        received: fingerprint,
                        expected: String::new(),
                    },
                    TrustProblem::FingerprintChanged {
                        address,
                        expected,
                        actual,
                    } => TrustPrompt {
                        kind: TrustPromptKind::FingerprintChanged,
                        address,
                        received: actual,
                        expected,
                    },
                    TrustProblem::IdentityChanged {
                        address,
                        expected,
                        actual,
                    } => TrustPrompt {
                        kind: TrustPromptKind::IdentityChanged,
                        address,
                        received: actual,
                        expected,
                    },
                });
            }
            NetEvent::Disconnected { reason, will_retry } => {
                state.ui.olm_ready = None;
                for conversation in &mut state.ui.dm_conversations {
                    conversation.e2ee_enabled = false;
                    conversation.pending_message = None;
                }
                if let Some(ui) = &state.webhooks {
                    ui.disconnected();
                }
                state.ui.voice = VoiceUiState::Off;
                for channel in &mut state.ui.channels {
                    channel.members.clear();
                }
                state.audio = None;
                state.voice_channel = None;
                state.last_pipeline_config = None;
                if will_retry {
                    state.ui.status_msg = Some(crate::ui::i18n::Message::with(
                        "Connection lost: {reason}",
                        vec![("reason", reason.to_string())],
                    ));
                } else {
                    state.ui.conn = ConnState::Disconnected;
                    state.ui.voice_target = None;
                    state.ui.showing_voice = false;
                    state.ui.clear_server_conversations();
                    state.ui.channels.clear();
                    state.ui.active_channel = None;
                    state.ui.user_names.clear();
                    state.ui.member_profiles.clear();
                    state.ui.rtt_ms = None;
                    state.ui.status_msg = if state.ui.trust_prompt.is_some() {
                        None
                    } else {
                        Some(crate::ui::i18n::Message::with(
                            "Disconnected: {reason}",
                            vec![("reason", reason.to_string())],
                        ))
                    };
                }
                if !will_retry {
                    state.ui.dm_conversations.clear();
                    state.ui.dm_messages.clear();
                    state.ui.active_dm_id = None;
                    state.ui.new_dm_input = None;
                    state.ui.private_mode = false;
                }
            }
            NetEvent::Reconnecting {
                attempt,
                delay_secs,
            } => {
                state.ui.voice = VoiceUiState::Off;
                state.audio = None;
                state.voice_channel = None;
                state.last_pipeline_config = None;
                state.ui.conn = ConnState::Reconnecting { attempt };
                state.ui.status_msg = Some(crate::ui::i18n::Message::with(
                    "Reconnecting in {delay_secs}s (attempt {attempt})",
                    vec![
                        ("delay_secs", delay_secs.to_string()),
                        ("attempt", attempt.to_string()),
                    ],
                ));
            }
            NetEvent::VoicePacket {
                channel_id,
                voice_seq,
                timestamp,
                opus_data,
                sender_id,
                ..
            } => {
                if !sender_id.is_empty() {
                    state.ui.last_remote_speaker_id = sender_id.clone();
                    state.ui.last_voice_packet_ms = std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .map(|d| d.as_millis() as u64)
                        .unwrap_or(0);
                }
                if !state.ui.deafen
                    && let Some(pipeline) = state.audio.as_ref()
                {
                    pipeline.push_voice(IncomingVoice {
                        voice_seq,
                        timestamp,
                        channel_id,
                        opus_data,
                    });
                }
            }
            NetEvent::E2eeDmKeyExchange { .. }
            | NetEvent::E2eeDmKeyExchangeAck { .. }
            | NetEvent::E2eeDmMessage { .. }
            | NetEvent::E2eeDmHistory { .. } => {
                state.ui.status_msg = Some("Legacy encrypted DMs are unsupported; use Olm messaging on an updated gateway.".into());
            }
            event => process_net_event(&mut state.ui, &state.net, event),
        }
    }
    // Capture/playback runs independently from incoming control packets.
    sync_voice_audio(state);
    flush_encoded_voice(state);
    report_audio_issues(state);
    log_audio_stats(state);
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
