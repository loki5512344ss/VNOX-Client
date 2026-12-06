mod queued;

use super::super::super::switch::ReconnectRequested;
use super::super::{VoiceState, handle_cmd, profile};
use super::olm::{drive_olm, reject_olm_send};
use crate::crypto::identity::Identity;
use crate::net::SessionOptions;
use crate::proto::{
    framing,
    payloads::{
        ChannelCreatePayload, ChannelDeletePayload, ChannelEditPayload, Disconnect,
        LeaveChannelPayload, PID_ATTACHMENT_FETCH, PID_CHANNEL_CREATE, PID_CHANNEL_DELETE,
        PID_CHANNEL_EDIT, PID_CHANNEL_LIST, PID_DISCONNECT, PID_LEAVE_CHANNEL,
        PID_NODE_SETTINGS_REQUEST, PID_READ_RECEIPT, ReadReceipt,
    },
    types::{NetCommand, NetEvent},
    wire,
};
use anyhow::Result;
use std::time::Instant;
use tokio::sync::mpsc;
use tracing::warn;

pub(super) struct Context<'a, W> {
    pub identity: &'a Identity,
    pub options: &'a SessionOptions,
    pub session_id: &'a str,
    pub stream: &'a mut W,
    pub seq: &'a mut u32,
    pub event_tx: &'a mpsc::Sender<NetEvent>,
    pub channels: &'a mut Vec<String>,
    pub olm: &'a mut Option<crate::net::dm::olm::Machine>,
    pub lnex_phase1: bool,
    pub node_settings: bool,
    pub voice_state: &'a mut Option<VoiceState>,
    pub voice_endpoint: &'a mut Option<std::net::SocketAddr>,
    pub forums: bool,
    pub refresh_profiles: bool,
    pub profile_job: &'a mut profile::RefreshTask,
    pub pending_profile_actions: &'a mut std::collections::VecDeque<NetCommand>,
    pub last_profile_refresh: &'a mut Option<Instant>,
}

pub(super) async fn handle(
    cmd: Option<NetCommand>,
    context: Context<'_, impl tokio::io::AsyncWrite + Unpin>,
) -> Result<bool> {
    let cmd = match cmd {
        Some(
            command @ (NetCommand::JoinChannel { .. }
            | NetCommand::SendChat { .. }
            | NetCommand::AttachmentUpload { .. }
            | NetCommand::ForumRequest(_)),
        ) => return queued::handle(command, context).await,
        command => command,
    };
    let Context {
        identity,
        options,
        session_id,
        stream,
        seq,
        event_tx,
        channels,
        olm,
        lnex_phase1,
        node_settings,
        voice_state,
        voice_endpoint,
        forums: _,
        refresh_profiles: _,
        profile_job,
        pending_profile_actions,
        last_profile_refresh: _,
    } = context;
    match cmd {
        Some(NetCommand::OlmSend {
            recipient_account_id,
            message_id,
            content,
            timestamp,
        }) => {
            if let Some(machine) = olm.as_mut() {
                let actions = machine.send(
                    &recipient_account_id,
                    &message_id,
                    &content,
                    timestamp,
                    std::time::Instant::now(),
                );
                match actions {
                    Ok(actions) => {
                        drive_olm(
                            machine,
                            Ok(actions),
                            session_id,
                            stream,
                            seq,
                            event_tx,
                            options,
                        )
                        .await?
                    }
                    Err(_) => {
                        reject_olm_send(machine, &message_id, session_id, event_tx).await;
                    }
                }
            } else {
                let _ = event_tx
                    .send(NetEvent::OlmSendRejected {
                        session_id: session_id.to_owned(),
                        message_id,
                    })
                    .await;
                let _ = event_tx.send(NetEvent::OlmWarning { session_id:session_id.to_owned(), message:"This gateway does not support encrypted messaging; your draft has been kept".into() }).await;
            }
        }
        Some(
            command @ (NetCommand::DeviceRequest(_)
            | NetCommand::ToDeviceRequest(_)
            | NetCommand::OpaqueBlobRequest(_)),
        ) => {
            crate::net::dm::phase1::write_command(lnex_phase1, stream, seq, &command, event_tx)
                .await?;
        }
        Some(NetCommand::AttachmentFetch {
            request_id,
            channel_id,
            attachment_id,
        }) => {
            framing::write(
                stream,
                PID_ATTACHMENT_FETCH,
                seq,
                &wire::encode(&wire::AttachmentFetch {
                    request_id,
                    channel_id,
                    attachment_id,
                })?,
            )
            .await?;
        }
        None | Some(NetCommand::Disconnect) => {
            profile::cancel(profile_job, pending_profile_actions);
            let _ = framing::write(
                stream,
                PID_DISCONNECT,
                seq,
                &wire::encode(&Disconnect {
                    reason: "bye".into(),
                })?,
            )
            .await;
            return Ok(true);
        }
        Some(NetCommand::Connect {
            address,
            auto_reconnect,
        }) => {
            profile::cancel(profile_job, pending_profile_actions);
            warn!("connect while connected to {address}, reconnecting");
            if channels.is_empty() {
                *channels = vec!["general".into()];
            }
            return Err(anyhow::Error::new(ReconnectRequested {
                address,
                auto_reconnect,
            }));
        }
        Some(NetCommand::LeaveChannel { channel_id }) => {
            profile::cancel_channel(pending_profile_actions, &channel_id);
            channels.retain(|c| c != &channel_id);
            if voice_state.as_ref().and_then(|value| value.channel_id())
                == Some(channel_id.as_str())
            {
                *voice_state = None;
                *voice_endpoint = None;
            }
            framing::write(
                stream,
                PID_LEAVE_CHANNEL,
                seq,
                &wire::encode(&LeaveChannelPayload { channel_id })?,
            )
            .await?;
        }
        Some(NetCommand::ChannelCreate {
            channel_id,
            channel_name,
            kind,
            guild_id,
            parent_id,
            position,
        }) => {
            let payload = wire::encode(&ChannelCreatePayload {
                channel_id,
                channel_name,
                kind,
                guild_id,
                parent_id,
                position,
            })?;
            framing::write(stream, PID_CHANNEL_CREATE, seq, &payload).await?;
        }
        Some(NetCommand::ChannelEdit {
            channel_id,
            channel_name,
            parent_id,
            position,
        }) => {
            let payload = wire::encode(&ChannelEditPayload {
                channel_id,
                channel_name,
                parent_id,
                position,
            })?;
            framing::write(stream, PID_CHANNEL_EDIT, seq, &payload).await?;
        }
        Some(NetCommand::ChannelDelete { channel_id }) => {
            let payload = wire::encode(&ChannelDeletePayload { channel_id })?;
            framing::write(stream, PID_CHANNEL_DELETE, seq, &payload).await?;
        }
        Some(NetCommand::NodeSettingsRequest(request)) => {
            if node_settings {
                framing::write(
                    stream,
                    PID_NODE_SETTINGS_REQUEST,
                    seq,
                    &wire::encode(&request)?,
                )
                .await?;
            }
        }
        Some(NetCommand::ChannelList) => {
            framing::write(stream, PID_CHANNEL_LIST, seq, b"").await?;
        }
        Some(NetCommand::SendVoice {
            channel_id,
            voice_seq: voice_pkt_seq,
            timestamp,
            opus_data,
        }) => {
            if let Some(voice) = voice_state.as_mut() {
                voice
                    .send(Some(channel_id), voice_pkt_seq, timestamp, &opus_data)
                    .await?;
            }
        }
        Some(NetCommand::ReadReceipt {
            channel_id,
            last_read_message_id,
        }) => {
            let payload = wire::encode(&ReadReceipt {
                channel_id,
                last_read_message_id,
                user_id: identity.pubkey_hex.clone(),
            })?;
            framing::write(stream, PID_READ_RECEIPT, seq, &payload).await?;
        }
        Some(other) => handle_cmd(other, stream, seq, identity).await?,
    }
    Ok(false)
}

/// UI tasks can outlive a node switch. Only the original authenticated session may
/// consume their channel mutation; wrappers cannot smuggle a connect or arbitrary command.
pub(super) fn command_for_session(command: NetCommand, current: &str) -> Option<NetCommand> {
    match command {
        NetCommand::ForSession {
            session_id,
            command,
        } => (session_id == current
            && matches!(
                &*command,
                NetCommand::ForumRequest(_)
                    | NetCommand::OlmSend { .. }
                    | NetCommand::DmStart { .. }
                    | NetCommand::JoinChannel { .. }
                    | NetCommand::ChannelCreate { .. }
                    | NetCommand::ChannelEdit { .. }
                    | NetCommand::ChannelDelete { .. }
                    | NetCommand::NodeSettingsRequest(_)
            ))
        .then_some(*command),
        NetCommand::OlmSend { .. } => None,
        command => Some(command),
    }
}
