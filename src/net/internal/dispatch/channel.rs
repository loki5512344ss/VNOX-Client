use crate::net::wire;
use anyhow::{Result, anyhow};
use tokio::sync::mpsc;

use super::super::super::payloads::{
    ChannelCreatePayload, ChannelDeletePayload, ChannelEditPayload, ChannelListPayload,
    ChannelStatePayload, ChatHistoryPayload, ChatMessagePayload, ErrorPayload,
    PID_ATTACHMENT_RESULT, PID_CHANNEL_CREATE, PID_CHANNEL_DELETE, PID_CHANNEL_EDIT,
    PID_CHANNEL_LIST, PID_CHANNEL_STATE, PID_CHAT_HISTORY, PID_CHAT_MESSAGE, PID_DISCONNECT,
    PID_ERROR, PID_PONG, PID_READ_RECEIPT_BROADCAST, PID_TYPING_START, PID_USER_JOIN,
    PID_USER_LEAVE, PongPayload, ReadReceiptBroadcast, TypingBroadcast, UserJoinPayload,
    UserLeavePayload,
};
use super::super::super::types::NetEvent;
use super::super::super::types::{ChannelListItem as InfoChannelListItem, ChatMsg, MemberInfo};

pub async fn handle(pid: u16, payload: &[u8], tx: &mpsc::Sender<NetEvent>) -> Result<()> {
    match pid {
        PID_ATTACHMENT_RESULT => {
            let _ = tx
                .send(NetEvent::AttachmentResult(wire::decode(payload)?))
                .await;
        }
        PID_CHANNEL_STATE => {
            let p: ChannelStatePayload = wire::decode(payload)?;
            let _ = tx
                .send(NetEvent::ChannelState {
                    channel_id: p.channel_id,
                    channel_name: p.channel_name,
                    kind: p.kind,
                    members: p
                        .members
                        .into_iter()
                        .map(|m| MemberInfo {
                            user_id: m.user_id,
                            nickname: m.nickname,
                            in_voice: m.in_voice,
                            account_id: m.account_id,
                            avatar_url: m.avatar_url,
                        })
                        .collect(),
                    voice_endpoint: p.voice_endpoint,
                    guild_id: p.guild_id,
                    parent_id: p.parent_id,
                    position: p.position,
                })
                .await;
        }
        PID_CHANNEL_CREATE => {
            let p: ChannelCreatePayload = wire::decode(payload)?;
            let _ = tx
                .send(NetEvent::ChannelCreated {
                    channel_id: p.channel_id,
                    channel_name: p.channel_name,
                    kind: p.kind,
                    guild_id: p.guild_id,
                    parent_id: p.parent_id,
                    position: p.position,
                })
                .await;
        }
        PID_CHANNEL_EDIT => {
            let p: ChannelEditPayload = wire::decode(payload)?;
            let _ = tx
                .send(NetEvent::ChannelEdited {
                    channel_id: p.channel_id,
                    channel_name: p.channel_name,
                    parent_id: p.parent_id,
                    position: p.position,
                })
                .await;
        }
        PID_CHANNEL_DELETE => {
            let p: ChannelDeletePayload = wire::decode(payload)?;
            let _ = tx
                .send(NetEvent::ChannelDeleted {
                    channel_id: p.channel_id,
                })
                .await;
        }
        PID_CHANNEL_LIST => {
            let p: ChannelListPayload = wire::decode(payload)?;
            let _ = tx
                .send(NetEvent::ChannelListEvent {
                    channels: p
                        .channels
                        .into_iter()
                        .map(|c| InfoChannelListItem {
                            channel_id: c.channel_id,
                            channel_name: c.channel_name,
                            kind: c.kind,
                            guild_id: c.guild_id,
                            parent_id: c.parent_id,
                            position: c.position,
                        })
                        .collect(),
                })
                .await;
        }
        PID_CHAT_MESSAGE => {
            let p: ChatMessagePayload = wire::decode(payload)?;
            let _ = tx
                .send(NetEvent::ChatMessage {
                    message_id: p.message_id,
                    channel_id: p.channel_id,
                    sender_id: p.sender_id.clone(),
                    nickname: p.sender_id,
                    content: p.content,
                    timestamp: p.timestamp,
                    reply_to: p.reply_to,
                })
                .await;
        }
        PID_CHAT_HISTORY => {
            let p: ChatHistoryPayload = wire::decode(payload)?;
            let _ = tx
                .send(NetEvent::ChatHistory {
                    channel_id: p.channel_id,
                    messages: p
                        .messages
                        .into_iter()
                        .map(|m| ChatMsg {
                            message_id: m.message_id,
                            sender_id: m.sender_id,
                            content: m.content,
                            timestamp: m.timestamp,
                            reply_to: m.reply_to,
                        })
                        .collect(),
                })
                .await;
        }
        PID_USER_JOIN => {
            let p: UserJoinPayload = wire::decode(payload)?;
            let _ = tx
                .send(NetEvent::UserJoin {
                    account_id: p.account_id,
                    avatar_url: p.avatar_url,
                    channel_id: p.channel_id,
                    user_id: p.user_id,
                    nickname: p.nickname,
                })
                .await;
        }
        PID_USER_LEAVE => {
            let p: UserLeavePayload = wire::decode(payload)?;
            let _ = tx
                .send(NetEvent::UserLeave {
                    channel_id: p.channel_id,
                    user_id: p.user_id,
                })
                .await;
        }
        PID_PONG => {
            let p: PongPayload = wire::decode(payload)?;
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_millis() as i64;
            let rtt_ms = (now - p.timestamp).max(0) as u32;
            let _ = tx.send(NetEvent::LatencyUpdate { rtt_ms }).await;
        }
        PID_READ_RECEIPT_BROADCAST => {
            let p: ReadReceiptBroadcast = wire::decode(payload)?;
            let _ = tx
                .send(NetEvent::ReadReceiptBroadcast {
                    channel_id: p.channel_id,
                    user_id: p.user_id,
                    last_read_message_id: p.last_read_message_id,
                })
                .await;
        }
        PID_ERROR => {
            let p: ErrorPayload = wire::decode(payload)?;
            let _ = tx
                .send(NetEvent::Error {
                    code: p.code,
                    message: p.message,
                })
                .await;
        }
        PID_DISCONNECT => return Err(anyhow!("server disconnected")),
        PID_TYPING_START => {
            let p: TypingBroadcast = wire::decode(payload)?;
            let _ = tx
                .send(NetEvent::TypingStart {
                    user_id: p.user_id,
                    nickname: p.nickname,
                    channel_id: p.channel_id,
                })
                .await;
        }
        _ => {}
    }
    Ok(())
}

#[cfg(test)]
mod profile_tests {
    include!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/unit/net__internal__dispatch__channel__profile_tests.rs"
    ));
}

#[cfg(test)]
mod channel_edit_tests {
    include!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/unit/net__internal__dispatch__channel__channel_edit_tests.rs"
    ));
}
