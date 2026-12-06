use std::collections::HashMap;

use vnox_client::audio::{AudioStage, IncomingVoice, PipelineConfig};
use vnox_client::net::NetHandle;
use vnox_client::proto::types::ChatMsg;
use vnox_client::proto::types::NetCommand;
use vnox_client::proto::types::NetEvent;
use vnox_client::proto::types::PresenceInfo;

use crate::ui::state::{ChatMessage, ConnState, UiState, VoiceUiState};

use crate::AppState;

pub fn process_net_events(state: &mut AppState) {
    crate::ui::forum::tick(&mut state.ui);
    crate::ui::channel_admin::tick(&mut state.ui);
    crate::ui::server_settings::tick(&mut state.ui);
    while let Some(event) = state.net.try_recv() {
        if let NetEvent::Connected {
            gateway, restored, ..
        } = &event
            && !crate::ui::connection::accepts_connected(&state.ui, gateway, *restored)
        {
            continue;
        }
        process_olm_event(&mut state.ui, &event);
        crate::ui::channel_admin::receive(&mut state.ui, &event);
        crate::ui::server_settings::receive(&mut state.ui, &event);
        if let Some(sound) = crate::ui::sounds::sound_for_event(
            &state.ui,
            &state.identity.pubkey_hex,
            &state.identity.nickname,
            &event,
        ) {
            crate::ui::sounds::play(state, sound);
        }
        crate::ui::forum::observe(&mut state.ui, &state.net, &event);
        match event {
            NetEvent::ForumResult(result) => crate::ui::forum::result(&mut state.ui, *result),
            NetEvent::ForumChanged(event) => crate::ui::forum::changed(&mut state.ui, *event),
            NetEvent::NodeSettingsResult { .. } => {}
            NetEvent::AccountRequired => {
                state.ui.connection.authentication_required = true;
            }
            NetEvent::AttachmentResult(result) => crate::ui::chat_media::receive(result),
            NetEvent::VoiceRevoked { channel_id } => {
                if state.voice_channel.as_deref() == Some(channel_id.as_str())
                    || state.ui.voice_target.as_deref() == Some(channel_id.as_str())
                {
                    state.ui.voice = VoiceUiState::Off;
                    state.ui.voice_target = None;
                    state.voice_channel = None;
                    state.audio = None;
                    state.last_pipeline_config = None;
                }
            }

            NetEvent::MediaEvent(event) => crate::ui::media::on_event(event),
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
                reset_olm_connection(&mut state.ui, restored);
                crate::ui::connection::connected(state);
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

fn canonical_account(value: &str) -> bool {
    uuid::Uuid::parse_str(value).is_ok_and(|id| !id.is_nil() && id.to_string() == value)
}

pub(crate) fn cache_olm_drafts(ui: &mut UiState) {
    let Some((gateway, auth)) = ui.olm_scope.clone() else {
        return;
    };
    if let Some(id) = &ui.active_dm_id {
        let key = format!("dm:{id}");
        if ui.chat_input.is_empty() {
            ui.drafts.remove(&key);
        } else {
            ui.drafts.insert(key, ui.chat_input.clone());
        }
    }
    for conversation in &ui.dm_conversations {
        let account = &conversation.other_account_id;
        if !canonical_account(account) {
            continue;
        }
        let scope = (gateway.clone(), auth.clone(), account.clone());
        match ui.drafts.get(&format!("dm:{}", conversation.dm_id)) {
            Some(text) if !text.is_empty() => {
                ui.olm_saved_drafts.insert(scope, text.clone());
            }
            _ => {
                ui.olm_saved_drafts.remove(&scope);
            }
        }
    }
}

pub(crate) fn begin_olm_scope(ui: &mut UiState, gateway: String, auth: String) {
    reset_olm_connection(ui, false);
    ui.olm_scope = Some((gateway, auth));
}

fn restore_olm_drafts(ui: &mut UiState) {
    let Some((gateway, auth)) = &ui.olm_scope else {
        return;
    };
    for ((saved_gateway, saved_auth, account), text) in &ui.olm_saved_drafts {
        if saved_gateway != gateway || saved_auth != auth {
            continue;
        }
        let id = format!("olm:{account}");
        if !ui
            .dm_conversations
            .iter()
            .any(|conversation| conversation.dm_id == id)
        {
            ui.dm_conversations.push(crate::ui::state::DmConversation {
                dm_id: id.clone(),
                other_account_id: account.clone(),
                other_nickname: account.clone(),
                unread_count: 0,
                e2ee_enabled: true,
                pending_message: None,
            });
        }
        ui.drafts
            .entry(format!("dm:{id}"))
            .or_insert_with(|| text.clone());
        if ui.active_dm_id.is_none() && ui.active_channel.is_none() {
            ui.active_dm_id = Some(id);
            ui.chat_input = text.clone();
        }
    }
}

fn reset_olm_connection(ui: &mut UiState, restored: bool) {
    cache_olm_drafts(ui);
    ui.olm_ready = None;
    for conversation in &mut ui.dm_conversations {
        conversation.e2ee_enabled = false;
        conversation.pending_message = None;
    }
    if !restored {
        if ui.active_dm_id.is_some() {
            ui.chat_input.clear();
        }
        ui.dm_conversations.clear();
        ui.dm_messages.clear();
        ui.active_dm_id = None;
        ui.drafts.retain(|key, _| !key.starts_with("dm:"));
    }
}

pub fn olm_send_command(ui: &UiState, id: &str, content: &str) -> Result<NetCommand, &'static str> {
    let ConnState::Connected { session_id, .. } = &ui.conn else {
        return Err("Not connected. Your draft has been kept.");
    };
    let Some((ready_session, own)) = &ui.olm_ready else {
        return Err("Encrypted messaging is not ready. Your draft has been kept.");
    };
    if ready_session != session_id || !canonical_account(own) {
        return Err("Encrypted session changed. Your draft has been kept.");
    }
    let conversation = ui
        .active_dm_id
        .as_ref()
        .and_then(|id| {
            ui.dm_conversations
                .iter()
                .find(|conversation| &conversation.dm_id == id)
        })
        .ok_or("No encrypted conversation selected. Your draft has been kept.")?;
    if !canonical_account(&conversation.other_account_id)
        || conversation.dm_id != format!("olm:{}", conversation.other_account_id)
        || !canonical_account(id)
    {
        return Err(
            "This gateway has not supplied a verified recipient account. Your draft has been kept.",
        );
    }
    if conversation.pending_message.is_some() {
        return Err("An encrypted send is still being prepared. Your draft has been kept.");
    }
    Ok(NetCommand::ForSession {
        session_id: session_id.clone(),
        command: Box::new(NetCommand::OlmSend {
            recipient_account_id: conversation.other_account_id.clone(),
            message_id: id.into(),
            content: content.into(),
            timestamp: std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_millis() as i64,
        }),
    })
}

fn process_olm_event(ui: &mut UiState, event: &NetEvent) {
    let (NetEvent::OlmReady { session_id, .. }
    | NetEvent::OlmUnavailable { session_id }
    | NetEvent::OlmMessage { session_id, .. }
    | NetEvent::OlmWarning { session_id, .. }
    | NetEvent::OlmSendRejected { session_id, .. }) = event
    else {
        return;
    };
    if !matches!(&ui.conn, ConnState::Connected { session_id:current, .. } if current == session_id)
    {
        return;
    }
    match event {
        NetEvent::OlmReady { account_id, .. } if canonical_account(account_id) => {
            ui.olm_ready = Some((session_id.clone(), account_id.clone()));
            restore_olm_drafts(ui);
            for conversation in &mut ui.dm_conversations {
                conversation.e2ee_enabled = canonical_account(&conversation.other_account_id);
            }
        }
        NetEvent::OlmUnavailable { .. } => {
            ui.olm_ready = None;
            for conversation in &mut ui.dm_conversations {
                conversation.e2ee_enabled = false;
                conversation.pending_message = None;
            }
        }
        NetEvent::OlmWarning { message, .. } => {
            ui.status_msg = Some(message.clone().into());
        }
        NetEvent::OlmSendRejected { message_id, .. } => {
            for conversation in &mut ui.dm_conversations {
                if conversation
                    .pending_message
                    .as_ref()
                    .is_some_and(|(id, _)| id == message_id)
                {
                    conversation.pending_message = None;
                }
            }
        }
        NetEvent::OlmMessage { message, .. } => {
            let Some((ready, own)) = &ui.olm_ready else {
                return;
            };
            if ready != session_id {
                return;
            }
            let outgoing = &message.sender_account_id == own;
            if !outgoing && &message.recipient_account_id != own {
                return;
            }
            let account = if outgoing {
                &message.recipient_account_id
            } else {
                &message.sender_account_id
            };
            if !canonical_account(account) {
                return;
            }
            let id = format!("olm:{account}");
            if !ui
                .dm_conversations
                .iter()
                .any(|conversation| conversation.dm_id == id)
            {
                ui.dm_conversations.push(crate::ui::state::DmConversation {
                    dm_id: id.clone(),
                    other_account_id: account.clone(),
                    other_nickname: account.clone(),
                    unread_count: 0,
                    e2ee_enabled: true,
                    pending_message: None,
                });
            }
            if let Some(conversation) = ui
                .dm_conversations
                .iter_mut()
                .find(|conversation| conversation.dm_id == id)
                && outgoing
                && conversation
                    .pending_message
                    .as_ref()
                    .is_some_and(|(pending, content)| {
                        pending == &message.message_id && content == &message.content
                    })
            {
                conversation.pending_message = None;
                let key = format!("dm:{id}");
                if ui.drafts.get(&key) == Some(&message.content) {
                    ui.drafts.remove(&key);
                }
                if ui.active_dm_id.as_deref() == Some(&id) && ui.chat_input == message.content {
                    ui.remember_draft(String::new());
                }
                if let Some((gateway, auth)) = &ui.olm_scope {
                    let key = (gateway.clone(), auth.clone(), account.clone());
                    if ui.olm_saved_drafts.get(&key) == Some(&message.content) {
                        ui.olm_saved_drafts.remove(&key);
                    }
                }
            }
            let history = ui.dm_messages.entry(id.clone()).or_default();
            if history
                .iter()
                .any(|item| item.message_id == message.message_id)
            {
                return;
            }
            history.push(ChatMessage {
                message_id: message.message_id.clone(),
                sender_id: message.sender_device_id.clone(),
                content: message.content.clone(),
                timestamp: message.timestamp,
                edited: false,
                reactions: HashMap::new(),
                reply_to: None,
            });
            if !outgoing
                && ui.active_dm_id.as_deref() != Some(&id)
                && let Some(conversation) = ui
                    .dm_conversations
                    .iter_mut()
                    .find(|conversation| conversation.dm_id == id)
            {
                conversation.unread_count = conversation.unread_count.saturating_add(1);
            }
            ui.scroll_bottom = true;
        }
        _ => {}
    }
}

fn process_net_event(ui: &mut UiState, net: &NetHandle, event: NetEvent) {
    match &event {
        NetEvent::ProfileUpdated(_)
        | NetEvent::ChannelState { .. }
        | NetEvent::ChannelCreated { .. }
        | NetEvent::ChannelEdited { .. }
        | NetEvent::ChannelDeleted { .. }
        | NetEvent::ChannelListEvent { .. }
        | NetEvent::ChatMessage { .. }
        | NetEvent::ChatHistory { .. }
        | NetEvent::UserJoin { .. }
        | NetEvent::UserLeave { .. }
        | NetEvent::Error { .. }
        | NetEvent::ProfileWarning { .. }
        | NetEvent::ReactionAdded { .. }
        | NetEvent::ReactionRemoved { .. }
        | NetEvent::MessageEdited { .. }
        | NetEvent::MessageDeleted { .. }
        | NetEvent::DmStart { .. }
        | NetEvent::DmMessage { .. }
        | NetEvent::DmHistory { .. }
        | NetEvent::ReadReceiptBroadcast { .. }
        | NetEvent::UserColor { .. } => chat_handle(ui, net, event),

        NetEvent::GuildList { .. }
        | NetEvent::GuildCreated { .. }
        | NetEvent::GuildDeleted { .. }
        | NetEvent::GuildMemberJoined { .. }
        | NetEvent::GuildMemberLeft { .. }
        | NetEvent::GuildMemberKicked { .. }
        | NetEvent::InviteCreated { .. }
        | NetEvent::InviteAccepted { .. }
        | NetEvent::InviteDeleted { .. }
        | NetEvent::RoleCreated { .. }
        | NetEvent::RoleDeleted { .. }
        | NetEvent::GuildAuditLog { .. }
        | NetEvent::GuildMemberList { .. }
        | NetEvent::GuildRoleList { .. }
        | NetEvent::FriendList { .. }
        | NetEvent::FriendRequested { .. }
        | NetEvent::FriendAccepted { .. }
        | NetEvent::FriendRemoved { .. }
        | NetEvent::BlockList { .. }
        | NetEvent::BlockedUser { .. }
        | NetEvent::UnblockedUser { .. } => social_handle(ui, event),

        NetEvent::LatencyUpdate { .. }
        | NetEvent::TypingStart { .. }
        | NetEvent::PresenceSync { .. }
        | NetEvent::PresenceUpdated { .. } => status_handle(ui, net, event),

        NetEvent::VoiceRevoked { .. }
        | NetEvent::AttachmentResult(_)
        | NetEvent::MediaEvent(_)
        | NetEvent::WebhookResult(_)
        | NetEvent::WebhookList(_)
        | NetEvent::ForumResult(_)
        | NetEvent::ForumChanged(_)
        | NetEvent::AccountRequired
        | NetEvent::NodeSettingsResult { .. }
        | NetEvent::WebhookError(_) => unreachable!("handled before generic UI dispatch"),
        NetEvent::OlmReady { .. }
        | NetEvent::OlmSendRejected { .. }
        | NetEvent::OlmUnavailable { .. }
        | NetEvent::OlmMessage { .. }
        | NetEvent::OlmWarning { .. }
        | NetEvent::DeviceResult(_)
        | NetEvent::ToDeviceResult(_)
        | NetEvent::OpaqueBlobResult(_)
        | NetEvent::Connected { .. }
        | NetEvent::Disconnected { .. }
        | NetEvent::TrustProblem(_)
        | NetEvent::Reconnecting { .. }
        | NetEvent::VoicePacket { .. }
        | NetEvent::E2eeDmKeyExchange { .. }
        | NetEvent::E2eeDmKeyExchangeAck { .. }
        | NetEvent::E2eeDmMessage { .. }
        | NetEvent::E2eeDmHistory { .. } => {}
    }
}

/// Reaction click: removes the local user's reaction when it is already set, adds it otherwise.
pub fn reaction_command(
    ui: &UiState,
    own_user_id: &str,
    channel_id: String,
    message_id: String,
    emoji: String,
) -> NetCommand {
    let already = ui
        .messages
        .get(&channel_id)
        .and_then(|messages| messages.iter().find(|m| m.message_id == message_id))
        .and_then(|m| m.reactions.get(&emoji))
        .is_some_and(|users| users.iter().any(|u| u == own_user_id));
    if already {
        NetCommand::ReactionRemove {
            channel_id,
            message_id,
            emoji,
        }
    } else {
        NetCommand::ReactionAdd {
            channel_id,
            message_id,
            emoji,
        }
    }
}

fn into_msg(m: ChatMsg) -> ChatMessage {
    ChatMessage {
        message_id: m.message_id,
        sender_id: m.sender_id,
        content: m.content,
        timestamp: m.timestamp,
        edited: false,
        reactions: HashMap::new(),
        reply_to: m.reply_to,
    }
}

fn parse_hex_color(hex: &str) -> Option<String> {
    let hex = hex.trim_start_matches('#');
    if hex.len() != 6 {
        return None;
    }
    u32::from_str_radix(hex, 16).ok()?;
    Some(hex.to_string())
}

/// Empty ChannelState is also the create acknowledgement, not permission to join/capture.
fn channel_state_confirms_join(ui: &UiState, id: &str, kind: &str, has_members: bool) -> bool {
    if kind == "voice" {
        ui.pending_voice_join.as_deref() == Some(id) || ui.voice_target.as_deref() == Some(id)
    } else {
        has_members
    }
}

fn chat_handle(ui: &mut UiState, net: &NetHandle, event: NetEvent) {
    match event {
        NetEvent::ProfileUpdated(profile) => {
            ui.apply_member_profile(profile);
        }
        NetEvent::ChannelState {
            channel_id,
            channel_name,
            kind,
            members,
            guild_id,
            parent_id,
            position,
            ..
        } => {
            let joined = channel_state_confirms_join(ui, &channel_id, &kind, !members.is_empty());
            let mems: Vec<String> = members
                .iter()
                .map(|m| {
                    ui.user_names.insert(m.user_id.clone(), m.nickname.clone());
                    ui.member_profiles.insert(
                        m.user_id.clone(),
                        (m.account_id.clone(), m.avatar_url.clone()),
                    );
                    m.user_id.clone()
                })
                .collect();
            if let Some(ch) = ui.channels.iter_mut().find(|c| c.id == channel_id) {
                ch.members = mems;
                ch.name = channel_name.clone();
                ch.parent_id = parent_id.clone();
                ch.position = position;
                if guild_id.is_some() {
                    ch.guild_id = guild_id.clone();
                }
            } else {
                ui.channels.push(crate::ui::state::Channel {
                    id: channel_id.clone(),
                    name: channel_name,
                    kind: kind.clone(),
                    guild_id: guild_id.clone(),
                    parent_id,
                    position,
                    members: mems,
                });
            }
            if kind == "voice" && joined {
                ui.voice_target = Some(channel_id.clone());
                if ui.pending_voice_join.as_deref() == Some(channel_id.as_str()) {
                    ui.pending_voice_join = None;
                }
                // A newly acknowledged join is also an explicit retry after an audio error.
                if matches!(ui.voice, VoiceUiState::Error(_)) {
                    ui.voice = VoiceUiState::Off;
                }
            } else if kind != "voice"
                && joined
                && ui.active_channel.is_none()
                && ui.active_dm_id.is_none()
            {
                ui.select_text_channel(channel_id.clone());
            }
            if joined {
                let net = net.clone();
                let ch_id = channel_id;
                tokio::spawn(async move {
                    net.send(NetCommand::ReadReceipt {
                        channel_id: ch_id,
                        last_read_message_id: uuid::Uuid::new_v4().to_string(),
                    })
                    .await;
                });
            }
        }
        NetEvent::ChannelCreated {
            channel_id,
            channel_name,
            kind,
            guild_id,
            parent_id,
            position,
        } => {
            if !ui.channels.iter().any(|c| c.id == channel_id) {
                ui.channels.push(crate::ui::state::Channel {
                    id: channel_id,
                    name: channel_name,
                    kind,
                    guild_id,
                    parent_id,
                    position,
                    members: Vec::new(),
                });
            }
        }
        NetEvent::ChannelEdited {
            channel_id,
            channel_name,
            parent_id,
            position,
        } => {
            if let Some(channel) = ui
                .channels
                .iter_mut()
                .find(|channel| channel.id == channel_id)
            {
                channel.name = channel_name;
                if let Some(parent) = parent_id {
                    channel.parent_id = (!parent.is_empty()).then_some(parent);
                }
                if let Some(position) = position {
                    channel.position = position;
                }
            }
        }
        NetEvent::ChannelDeleted { channel_id } => {
            ui.channels.retain(|c| c.id != channel_id);
            if ui.active_channel.as_deref() == Some(&channel_id) {
                ui.active_channel = ui.channels.first().map(|c| c.id.clone());
            }
            ui.messages.remove(&channel_id);
            if ui.voice_target.as_deref() == Some(&channel_id) {
                ui.voice_target = None;
                ui.showing_voice = false;
            }
        }
        NetEvent::ChannelListEvent { channels } => {
            let old: std::collections::HashMap<String, crate::ui::state::Channel> =
                std::mem::take(&mut ui.channels)
                    .into_iter()
                    .map(|c| (c.id.clone(), c))
                    .collect();
            ui.channels = channels
                .into_iter()
                .map(|c| {
                    let members = old
                        .get(&c.channel_id)
                        .map(|o| o.members.clone())
                        .unwrap_or_default();
                    crate::ui::state::Channel {
                        id: c.channel_id,
                        name: c.channel_name,
                        kind: c.kind,
                        guild_id: c.guild_id,
                        parent_id: c.parent_id,
                        position: c.position,
                        members,
                    }
                })
                .collect();
            if ui.active_channel.is_none()
                && ui.active_dm_id.is_none()
                && !ui.browsing_dms
                && let Some(id) = ui
                    .channels
                    .iter()
                    .find(|c| c.kind == "text")
                    .map(|c| c.id.clone())
            {
                ui.select_text_channel(id.clone());
                let net = net.clone();
                tokio::spawn(async move {
                    net.send(NetCommand::JoinChannel { channel_id: id }).await;
                });
            }
        }
        NetEvent::UserJoin {
            channel_id,
            user_id,
            nickname,
            account_id,
            avatar_url,
        } => {
            ui.member_profiles
                .insert(user_id.clone(), (account_id, avatar_url));
            ui.user_names.insert(user_id.clone(), nickname.clone());
            if let Some(ch) = ui.channels.iter_mut().find(|c| c.id == channel_id)
                && !ch.members.contains(&user_id)
            {
                ch.members.push(user_id);
            }
        }
        NetEvent::UserLeave {
            channel_id,
            user_id,
        } => {
            if let Some(ch) = ui.channels.iter_mut().find(|c| c.id == channel_id) {
                ch.members.retain(|m| m != &user_id);
            }
        }
        NetEvent::DmStart {
            dm_id,
            other_account_id,
            other_nickname,
            messages,
            unread_count,
            ..
        } => {
            // Legacy history stays under its original, unencrypted conversation.
            // The immutable gateway AUTH→account mapping opens a separate Olm view.
            if canonical_account(&other_account_id) {
                let id = format!("olm:{other_account_id}");
                if let Some(conversation) = ui
                    .dm_conversations
                    .iter_mut()
                    .find(|conversation| conversation.dm_id == id)
                {
                    conversation.other_nickname = other_nickname;
                } else {
                    ui.dm_conversations.push(crate::ui::state::DmConversation {
                        dm_id: id.clone(),
                        other_account_id,
                        other_nickname,
                        unread_count: 0,
                        e2ee_enabled: ui.olm_ready.is_some(),
                        pending_message: None,
                    });
                }
                ui.select_dm(id);
                return;
            }
            if !ui.dm_conversations.iter().any(|c| c.dm_id == dm_id) {
                ui.dm_conversations.push(crate::ui::state::DmConversation {
                    dm_id: dm_id.clone(),
                    other_nickname,
                    unread_count,
                    e2ee_enabled: false,
                    other_account_id: String::new(),
                    pending_message: None,
                });
            }
            ui.dm_messages
                .insert(dm_id.clone(), messages.into_iter().map(into_msg).collect());
            ui.select_dm(dm_id);
        }
        NetEvent::ChatMessage {
            message_id,
            channel_id,
            sender_id,
            content,
            timestamp,
            reply_to,
            ..
        } => {
            ui.messages
                .entry(channel_id)
                .or_default()
                .push(ChatMessage {
                    message_id,
                    sender_id,
                    content,
                    timestamp,
                    edited: false,
                    reactions: HashMap::new(),
                    reply_to,
                });
            ui.scroll_bottom = true;
        }
        NetEvent::ChatHistory {
            channel_id,
            messages,
        } => {
            ui.messages
                .insert(channel_id, messages.into_iter().map(into_msg).collect());
            ui.scroll_bottom = true;
        }
        NetEvent::ProfileWarning {
            message,
            rejected_join,
        } => {
            // A failed background refresh still sends the valid queued join using the
            // last verified profile. Cancel only a join this warning explicitly rejected.
            if rejected_join
                .as_deref()
                .is_some_and(|channel| ui.pending_voice_join.as_deref() == Some(channel))
            {
                ui.cancel_pending_voice_join();
            }
            ui.status_msg = Some(crate::ui::i18n::text(&message).into());
        }
        NetEvent::Error { message, .. } => {
            ui.cancel_pending_voice_join();
            if message.starts_with("media:") {
                crate::ui::media::on_error(&message);
            }
            ui.status_msg = Some(crate::ui::i18n::Message::with(
                "Server error: {message}",
                vec![("message", message.to_string())],
            ));
        }
        NetEvent::ReactionAdded {
            channel_id,
            message_id,
            user_id,
            emoji,
        } => {
            if let Some(msgs) = ui.messages.get_mut(&channel_id)
                && let Some(msg) = msgs.iter_mut().find(|m| m.message_id == message_id)
            {
                msg.reactions.entry(emoji).or_default().push(user_id);
            }
        }
        NetEvent::ReactionRemoved {
            channel_id,
            message_id,
            user_id,
            emoji,
        } => {
            if let Some(msgs) = ui.messages.get_mut(&channel_id)
                && let Some(msg) = msgs.iter_mut().find(|m| m.message_id == message_id)
                && let Some(users) = msg.reactions.get_mut(&emoji)
            {
                users.retain(|u| u != &user_id);
                if users.is_empty() {
                    msg.reactions.remove(&emoji);
                }
            }
        }
        NetEvent::MessageEdited {
            channel_id,
            message_id,
            content,
            ..
        } => {
            if let Some(msgs) = ui.messages.get_mut(&channel_id)
                && let Some(msg) = msgs.iter_mut().find(|m| m.message_id == message_id)
            {
                msg.content = content;
                msg.edited = true;
            }
        }
        NetEvent::MessageDeleted {
            channel_id,
            message_id,
        } => {
            if let Some(msgs) = ui.messages.get_mut(&channel_id) {
                msgs.retain(|m| m.message_id != message_id);
            }
        }
        NetEvent::DmMessage {
            dm_id,
            sender_id,
            content,
            timestamp,
            ..
        } => {
            ui.dm_messages
                .entry(dm_id.clone())
                .or_default()
                .push(ChatMessage {
                    message_id: uuid::Uuid::new_v4().to_string(),
                    sender_id,
                    content,
                    timestamp,
                    edited: false,
                    reactions: HashMap::new(),
                    reply_to: None,
                });
            if ui.active_dm_id.as_deref() != Some(&dm_id)
                && let Some(c) = ui.dm_conversations.iter_mut().find(|c| c.dm_id == dm_id)
            {
                c.unread_count += 1;
            }
        }
        NetEvent::DmHistory { dm_id, messages } => {
            ui.dm_messages
                .insert(dm_id, messages.into_iter().map(into_msg).collect());
        }
        NetEvent::ReadReceiptBroadcast {
            channel_id,
            user_id,
            last_read_message_id,
        } => {
            ui.read_receipts
                .entry(channel_id)
                .or_default()
                .insert(user_id, last_read_message_id);
        }
        NetEvent::UserColor { user_id, color } => {
            if let Some(c) = parse_hex_color(&color) {
                ui.user_colors.insert(user_id, c);
            }
        }
        _ => {}
    }
}

fn social_handle(ui: &mut UiState, event: NetEvent) {
    match event {
        NetEvent::GuildAuditLog { .. } => {}
        NetEvent::GuildMemberList { .. } => {}
        NetEvent::GuildRoleList { .. } => {}
        NetEvent::BlockList { blocked } => {
            ui.blocked_users = blocked;
        }
        NetEvent::BlockedUser { user_id } => {
            if !ui.blocked_users.contains(&user_id) {
                ui.blocked_users.push(user_id);
            }
        }
        NetEvent::UnblockedUser { user_id } => {
            ui.blocked_users.retain(|u| u != &user_id);
        }
        NetEvent::GuildList { guilds } => {
            ui.guilds = guilds
                .into_iter()
                .map(|g| crate::ui::state::GuildState {
                    guild_id: g.guild_id,
                    name: g.name,
                    member_count: g.member_count,
                })
                .collect();
        }
        NetEvent::GuildCreated { guild_id, name, .. } => {
            ui.guilds.push(crate::ui::state::GuildState {
                guild_id: guild_id.clone(),
                name,
                member_count: 1,
            });
            ui.active_guild_id = Some(guild_id);
        }
        NetEvent::GuildDeleted { guild_id } => {
            ui.guilds.retain(|g| g.guild_id != guild_id);
            if ui.active_guild_id.as_deref() == Some(&guild_id) {
                ui.active_guild_id = None;
            }
        }
        NetEvent::GuildMemberJoined {
            guild_id,
            user_id: _,
            nickname: _,
        } => {
            if let Some(g) = ui.guilds.iter_mut().find(|g| g.guild_id == guild_id) {
                g.member_count += 1;
            }
        }
        NetEvent::GuildMemberLeft {
            guild_id,
            user_id: _,
        } => {
            if let Some(g) = ui.guilds.iter_mut().find(|g| g.guild_id == guild_id) {
                g.member_count = g.member_count.saturating_sub(1);
            }
        }
        NetEvent::GuildMemberKicked {
            guild_id,
            user_id: _,
        } => {
            if let Some(g) = ui.guilds.iter_mut().find(|g| g.guild_id == guild_id) {
                g.member_count = g.member_count.saturating_sub(1);
            }
        }
        NetEvent::InviteCreated { .. } => {}
        NetEvent::InviteAccepted {
            guild_id,
            guild_name,
        } if !ui.guilds.iter().any(|g| g.guild_id == guild_id) => {
            ui.guilds.push(crate::ui::state::GuildState {
                guild_id,
                name: guild_name,
                member_count: 1,
            });
        }
        NetEvent::InviteDeleted { .. } => {}
        NetEvent::RoleCreated { .. } => {}
        NetEvent::RoleDeleted { .. } => {}
        NetEvent::FriendList { friends } => {
            ui.friends = friends
                .into_iter()
                .map(|f| crate::ui::state::FriendState {
                    user_id: f.user_id,
                    nickname: f.nickname,
                })
                .collect();
        }
        NetEvent::FriendRequested { user_id, nickname } => {
            ui.pending_friend_requests
                .push(crate::ui::state::FriendState { user_id, nickname });
        }
        NetEvent::FriendAccepted { user_id, nickname } => {
            ui.pending_friend_requests.retain(|f| f.user_id != user_id);
            if !ui.friends.iter().any(|f| f.user_id == user_id) {
                ui.friends
                    .push(crate::ui::state::FriendState { user_id, nickname });
            }
        }
        NetEvent::FriendRemoved { user_id } => {
            ui.friends.retain(|f| f.user_id != user_id);
            ui.pending_friend_requests.retain(|f| f.user_id != user_id);
        }
        _ => {}
    }
}

fn status_handle(ui: &mut UiState, _net: &NetHandle, event: NetEvent) {
    match event {
        NetEvent::LatencyUpdate { rtt_ms } => {
            ui.rtt_ms = Some(rtt_ms);
        }
        NetEvent::TypingStart {
            user_id,
            nickname,
            channel_id,
        } => {
            let entry = ui.typing_users.entry(channel_id).or_default();
            entry.retain(|(u, _)| u != &user_id);
            entry.push((nickname, std::time::Instant::now()));
        }
        NetEvent::PresenceSync { presences } => {
            for p in presences {
                ui.presences.insert(p.user_id.clone(), p);
            }
        }
        NetEvent::PresenceUpdated {
            user_id,
            status,
            custom_status,
            activity,
        } => {
            ui.presences.insert(
                user_id.clone(),
                PresenceInfo {
                    user_id,
                    status,
                    custom_status,
                    activity,
                    activity_text: None,
                },
            );
        }
        _ => {}
    }
}

pub fn pipeline_config(channel_id: &str, state: &AppState) -> PipelineConfig {
    PipelineConfig {
        channel_key: vnox_client::net::features::voice::channel_key(channel_id),
        mic_device_id: state.ui.mic_device_id.clone(),
        output_device_id: state.ui.output_device_id.clone(),
        voice_bitrate_kbps: state.ui.voice_bitrate,
        packet_interval: state.ui.packet_interval,
    }
}

pub fn start_voice(state: &mut AppState, channel_id: &str) {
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
                crate::ui::sounds::play(state, vnox_client::audio::sounds::SoundEvent::VoiceJoined);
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

pub fn stop_voice(state: &mut AppState) {
    if let Some(audio) = state.audio.take() {
        state.audio_shutdown = Some(audio.shutdown_signal());
    }
    state.voice_channel = None;
    state.last_pipeline_config = None;
    state.ui.voice = VoiceUiState::Off;
    state.ui.voice_joined_at = None;
}

pub fn sync_voice_audio(state: &mut AppState) {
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

pub fn flush_encoded_voice(state: &mut AppState) {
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

/// Surfaces capture and playback failures instead of leaving a "connected" room that is mute.
fn report_audio_issues(state: &mut AppState) {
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
        crate::ui::sounds::play(state, vnox_client::audio::sounds::SoundEvent::Error);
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
fn log_audio_stats(state: &AppState) {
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

/// A live capture pipeline must belong to the room the client is currently targeting. When the
/// target disappears (room deleted, access revoked) or moves elsewhere, the microphone stops
/// immediately, independent of what a pending join is waiting for.
fn pipeline_should_stop(target: Option<&str>, live_channel: Option<&str>) -> bool {
    live_channel.is_some() && live_channel != target
}

#[cfg(test)]
mod voice_pipeline_tests {
    include!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/unit/ui__update__voice_pipeline_tests.rs"
    ));
}

#[cfg(test)]
mod reaction_tests {
    include!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/unit/ui__update__reaction_tests.rs"
    ));
}

#[cfg(test)]
mod channel_creation_regressions {
    include!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/unit/ui__update__channel_creation_regressions.rs"
    ));
}

#[cfg(test)]
mod profile_warning_regressions {
    include!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/unit/ui__update__profile_warning_regressions.rs"
    ));
}

#[cfg(test)]
mod first_join_avatar_tests {
    include!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/unit/ui__update__first_join_avatar_tests.rs"
    ));
}

#[cfg(test)]
mod olm_tests {
    include!(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/unit/olm_ui.rs"));
}
