//! Coalesced profile refresh helpers. HTTP runs in a separate task, never in the UDP loop.
use crate::{
    identity::Identity,
    net::{framing, payloads::*, types::NetCommand, wire},
};
use anyhow::{Context, Result};
use std::collections::VecDeque;
use std::time::{Duration, Instant};
use tokio::io::{AsyncWrite, AsyncWriteExt};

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
    identity: &Identity,
    channels: &mut Vec<String>,
    pending: &mut VecDeque<NetCommand>,
) -> Result<()> {
    while let Some(action) = pending.pop_front() {
        match action {
            NetCommand::ForumRequest(request) => {
                crate::net::forum::write(stream, seq, &request).await?;
            }
            NetCommand::JoinChannel { channel_id } => {
                super::core::track_channel(channels, &channel_id);
                framing::write(
                    stream,
                    PID_JOIN_CHANNEL,
                    seq,
                    &wire::encode(&JoinChannelPayload { channel_id })?,
                )
                .await?;
            }
            NetCommand::SendChat {
                channel_id,
                content,
                reply_to,
            } => {
                let message = ChatMessagePayload {
                    message_id: super::core::uuid_v4(),
                    channel_id,
                    sender_id: identity.pubkey_hex.clone(),
                    content,
                    timestamp: super::core::now_ms(),
                    edited: false,
                    reply_to,
                };
                framing::write(stream, PID_CHAT_MESSAGE, seq, &wire::encode(&message)?).await?;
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
mod tests {
    use super::*;
    #[tokio::test]
    async fn legacy_session_without_live_profiles_sends_chat_voice_and_image_without_profile_packet()
     {
        let legacy: wire::Session = wire::decode(&[10, 1, b's', 18, 1, b't']).unwrap();
        assert!(!legacy.live_profiles);
        assert!(
            !due(legacy.live_profiles, None),
            "legacy actions never wait for profile HTTP"
        );
        let identity = crate::identity::generate("legacy");
        let (mut stream, mut peer) = tokio::io::duplex(65536);
        let mut seq = 2;
        let mut sent = None;
        send(
            legacy.live_profiles,
            &mut stream,
            &mut seq,
            b"not supported".to_vec(),
            &mut sent,
        )
        .await
        .unwrap();
        assert!(sent.is_none());
        let mut pending = VecDeque::from([
            NetCommand::SendChat {
                channel_id: "general".into(),
                content: "legacy message".into(),
                reply_to: None,
            },
            NetCommand::JoinChannel {
                channel_id: "voice".into(),
            },
            NetCommand::AttachmentUpload {
                request_id: "image".into(),
                channel_id: "general".into(),
                data: vec![1, 2, 3],
            },
        ]);
        actions(
            &mut stream,
            &mut seq,
            &identity,
            &mut vec!["general".into()],
            &mut pending,
        )
        .await
        .unwrap();
        for expected in [PID_CHAT_MESSAGE, PID_JOIN_CHANNEL, PID_ATTACHMENT_UPLOAD] {
            assert_eq!(framing::read(&mut peer).await.unwrap().packet_id, expected);
        }
    }
    #[test]
    fn image_actions_share_bounded_byte_budget_and_leave_cancels_upload() {
        let mut pending = VecDeque::new();
        assert!(enqueue(
            &mut pending,
            NetCommand::AttachmentUpload {
                request_id: "one".into(),
                channel_id: "general".into(),
                data: vec![0; 3 * 1024 * 1024]
            }
        ));
        assert!(!enqueue(
            &mut pending,
            NetCommand::AttachmentUpload {
                request_id: "two".into(),
                channel_id: "general".into(),
                data: vec![0; 3 * 1024 * 1024]
            }
        ));
        assert_eq!(pending.len(), 1);
        cancel_channel(&mut pending, "general");
        assert!(pending.is_empty());
    }
    #[tokio::test]
    async fn disconnect_switch_and_session_drop_cancel_refresh_and_never_replay_pending_actions() {
        for session_end in [false, true] {
            let identity = crate::identity::generate("test");
            let (mut stream, mut peer) = tokio::io::duplex(65536);
            let mut pending = VecDeque::from([
                NetCommand::SendChat {
                    channel_id: "old-node-channel".into(),
                    content: "old message".into(),
                    reply_to: None,
                },
                NetCommand::JoinChannel {
                    channel_id: "old-voice".into(),
                },
            ]);
            let mut job = RefreshTask {
                task: Some(tokio::spawn(async {
                    std::future::pending::<Result<Vec<u8>>>().await
                })),
            };
            let aborted = job.task.as_ref().unwrap().abort_handle();
            if session_end {
                drop(job);
                pending.clear();
            } else {
                cancel(&mut job, &mut pending);
                drop(job);
            }
            tokio::task::yield_now().await;
            assert!(aborted.is_finished());
            let mut channels = vec!["new-node-channel".to_owned()];
            actions(&mut stream, &mut 2, &identity, &mut channels, &mut pending)
                .await
                .unwrap();
            assert_eq!(channels, vec!["new-node-channel"]);
            assert!(
                tokio::time::timeout(Duration::from_millis(5), framing::read(&mut peer))
                    .await
                    .is_err()
            );
        }
    }
    #[test]
    fn pending_actions_are_bounded_coalesce_duplicate_joins_and_leave_cancels_channel() {
        let mut pending = VecDeque::new();
        for _ in 0..100 {
            assert!(enqueue(
                &mut pending,
                NetCommand::JoinChannel {
                    channel_id: "voice".into()
                }
            ));
        }
        assert_eq!(pending.len(), 1);
        for _ in 0..31 {
            assert!(enqueue(
                &mut pending,
                NetCommand::SendChat {
                    channel_id: "general".into(),
                    content: "message".into(),
                    reply_to: None
                }
            ));
        }
        assert!(!enqueue(
            &mut pending,
            NetCommand::JoinChannel {
                channel_id: "overflow".into()
            }
        ));
        cancel_channel(&mut pending, "voice");
        assert_eq!(pending.len(), 31);
        cancel_channel(&mut pending, "general");
        assert!(pending.is_empty());
    }
    #[tokio::test]
    async fn fresh_proof_precedes_chat_and_voice_join_without_disconnect_or_duplicate_join() {
        let identity = crate::identity::generate("old");
        let (mut stream, mut peer) = tokio::io::duplex(65536);
        let mut pending = VecDeque::from([
            NetCommand::SendChat {
                channel_id: "general".into(),
                content: "new message".into(),
                reply_to: None,
            },
            NetCommand::JoinChannel {
                channel_id: "voice-room".into(),
            },
            NetCommand::AttachmentUpload {
                request_id: "image".into(),
                channel_id: "general".into(),
                data: vec![1, 2, 3],
            },
        ]);
        let mut channels = vec!["general".to_owned()];
        let mut seq = 0;
        let mut last = None;
        send(
            true,
            &mut stream,
            &mut seq,
            b"signed fresh proof".to_vec(),
            &mut last,
        )
        .await
        .unwrap();
        actions(
            &mut stream,
            &mut seq,
            &identity,
            &mut channels,
            &mut pending,
        )
        .await
        .unwrap();
        assert_eq!(
            framing::read(&mut peer).await.unwrap().packet_id,
            PID_PROFILE_UPDATE
        );
        assert_eq!(
            framing::read(&mut peer).await.unwrap().packet_id,
            PID_CHAT_MESSAGE
        );
        assert_eq!(
            framing::read(&mut peer).await.unwrap().packet_id,
            PID_JOIN_CHANNEL
        );
        assert_eq!(
            framing::read(&mut peer).await.unwrap().packet_id,
            PID_ATTACHMENT_UPLOAD
        );
        assert!(pending.is_empty());
        assert_eq!(channels, vec!["general", "voice-room"]);
        assert!(!due(true, Some(Instant::now())));
        assert!(due(true, None));
    }
}
