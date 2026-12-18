//! Coalesced profile refresh helpers. HTTP runs in a separate task, never in the UDP loop.
use crate::net::dm::devices::Negotiated;
use crate::{
    crypto::identity::Identity,
    proto::{
        framing,
        payloads::{PID_ATTACHMENT_UPLOAD, PID_PROFILE_UPDATE},
        types::{NetCommand, NetEvent},
        wire,
    },
};
use anyhow::{Context, Result};
use std::collections::VecDeque;
use std::time::{Duration, Instant};
use tokio::io::{AsyncWrite, AsyncWriteExt};
use tokio::sync::mpsc;

#[derive(Default)]
pub(super) struct RefreshTask {
    pub task: Option<tokio::task::JoinHandle<Result<Vec<u8>>>>,
}
impl Drop for RefreshTask {
    fn drop(&mut self) {
        if let Some(task) = self.task.take() {
            task.abort();
        }
    }
}
pub(super) fn cancel(task: &mut RefreshTask, pending: &mut VecDeque<NetCommand>) {
    if let Some(task) = task.task.take() {
        task.abort();
    }
    pending.clear();
}
pub(super) fn cancel_channel(pending: &mut VecDeque<NetCommand>, channel: &str) {
    pending.retain(|action| !matches!(action, NetCommand::JoinChannel {channel_id} | NetCommand::SendChat {channel_id,..} | NetCommand::AttachmentUpload {channel_id,..} if channel_id == channel));
}
fn bytes(command: &NetCommand) -> usize {
    match command {
        NetCommand::AttachmentUpload {
            data,
            request_id,
            channel_id,
        } => data.len() + request_id.len() + channel_id.len(),
        NetCommand::SendChat {
            content,
            channel_id,
            reply_to,
        } => content.len() + channel_id.len() + reply_to.as_ref().map_or(0, String::len),
        NetCommand::JoinChannel { channel_id } => channel_id.len(),
        NetCommand::ForumRequest(request) => {
            request.request_id.len()
                + request.channel_id.len()
                + request.topic_id.len()
                + request.message_id.len()
                + request.title.len()
                + request.content.len()
        }
        _ => 0,
    }
}
pub(super) fn enqueue(pending: &mut VecDeque<NetCommand>, command: NetCommand) -> bool {
    if let NetCommand::JoinChannel {channel_id}=&command
        && pending.iter().any(|action|matches!(action, NetCommand::JoinChannel {channel_id:queued} if queued==channel_id)) {return true;}
    if pending.len() >= 32
        || pending
            .iter()
            .map(bytes)
            .sum::<usize>()
            .saturating_add(bytes(&command))
            > 4 * 1024 * 1024
    {
        return false;
    }
    pending.push_back(command);
    true
}
pub(super) const PROFILE_TTL: Duration = Duration::from_secs(5);
pub(super) fn due(enabled: bool, last: Option<Instant>) -> bool {
    enabled && last.is_none_or(|at| at.elapsed() >= PROFILE_TTL)
}
pub(super) fn refresh(identity: &Identity) -> tokio::task::JoinHandle<Result<Vec<u8>>> {
    let identity = identity.clone();
    tokio::spawn(async move {
        tokio::time::timeout(
            Duration::from_secs(12),
            crate::net::account::admission_proof(&identity),
        )
        .await
        .context("Central profile refresh timed out")?
    })
}
pub(super) async fn send(
    enabled: bool,
    stream: &mut (impl AsyncWrite + Unpin),
    seq: &mut u32,
    proof: Vec<u8>,
    last_sent: &mut Option<Vec<u8>>,
) -> Result<()> {
    if enabled && last_sent.as_ref() != Some(&proof) {
        framing::write(
            stream,
            PID_PROFILE_UPDATE,
            seq,
            &wire::encode(&wire::ProfileUpdate {
                account_proof: proof.clone(),
            })?,
        )
        .await?;
        *last_sent = Some(proof);
    }
    Ok(())
}
pub(super) async fn actions(
    stream: &mut (impl AsyncWrite + Unpin),
    seq: &mut u32,
    channels: &mut Vec<String>,
    pending: &mut VecDeque<NetCommand>,
    typed: &mut crate::net::typed::State,
    negotiated: Negotiated,
    events: &mpsc::Sender<NetEvent>,
) -> Result<()> {
    while let Some(action) = pending.pop_front() {
        match action {
            NetCommand::ForumRequest(request) => {
                crate::net::features::forum::write(stream, seq, &request).await?;
            }
            command @ NetCommand::JoinChannel { .. } => {
                if let NetCommand::JoinChannel { channel_id } = &command {
                    super::core::track_channel(channels, channel_id);
                }
                if !typed
                    .write_command(negotiated, stream, seq, &command, events)
                    .await?
                {
                    anyhow::bail!("join channel must use a typed v5 body");
                }
            }
            command @ NetCommand::SendChat { .. } => {
                if !typed
                    .write_command(negotiated, stream, seq, &command, events)
                    .await?
                {
                    anyhow::bail!("send chat must use a typed v5 body");
                }
            }
            NetCommand::AttachmentUpload {
                request_id,
                channel_id,
                data,
            } => {
                framing::write(
                    stream,
                    PID_ATTACHMENT_UPLOAD,
                    seq,
                    &wire::encode(&wire::AttachmentUpload {
                        request_id,
                        channel_id,
                        data,
                    })?,
                )
                .await?;
            }
            _ => unreachable!(
                "only chat, image, forum mutation and join commands can wait for profile refresh"
            ),
        }
    }
    stream.flush().await?;
    Ok(())
}

#[cfg(test)]
#[path = "../../../../tests/unit/net/session/handlers/profile/tests.rs"]
mod tests;
