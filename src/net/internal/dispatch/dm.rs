use crate::net::wire;
use anyhow::Result;
use tokio::sync::mpsc;
use tracing::debug;

use super::super::super::payloads::{
    ChatMessagePayload, DmHistoryPayload, DmMessagePayload, DmStartResponsePayload,
    E2eeDmHistoryPayload, E2eeDmKeyExchangeAckPayload, E2eeDmKeyExchangePayload,
    E2eeDmMessagePayload, FriendEventPayload, FriendListPayload, MessageDeletePayload,
    PID_DM_HISTORY, PID_DM_MESSAGE, PID_DM_START, PID_E2EE_DM_HISTORY, PID_E2EE_DM_KEY_EXCHANGE,
    PID_E2EE_DM_KEY_EXCHANGE_ACK, PID_E2EE_DM_MESSAGE, PID_FRIEND_EVENT, PID_FRIEND_LIST,
    PID_MESSAGE_DELETE, PID_MESSAGE_EDIT, PID_MESSAGE_REACTION_ADD, PID_MESSAGE_REACTION_REMOVE,
    ReactionPayload,
};
use super::super::super::types::{ChatMsg, FriendInfo, NetEvent};

pub async fn handle(pid: u16, payload: &[u8], tx: &mpsc::Sender<NetEvent>) -> Result<()> {
    match pid {
        PID_DM_START => {
            let p: DmStartResponsePayload = wire::decode(payload)?;
            let _ = tx
                .send(NetEvent::DmStart {
                    dm_id: p.dm_id,
                    other_user_id: p.other_user_id,
                    other_account_id: p.other_account_id,
                    other_nickname: p.other_nickname,
                    messages: p
                        .messages
                        .into_iter()
                        .map(|m| ChatMsg {
                            message_id: String::new(),
                            sender_id: m.sender_id,
                            content: m.content,
                            timestamp: m.timestamp,
                            reply_to: None,
                        })
                        .collect(),
                    unread_count: p.unread_count,
                })
                .await;
        }
        PID_DM_MESSAGE => {
            let p: DmMessagePayload = wire::decode(payload)?;
            let _ = tx
                .send(NetEvent::DmMessage {
                    dm_id: p.dm_id,
                    sender_id: p.sender_id,
                    content: p.content,
                    timestamp: p.timestamp,
                })
                .await;
        }
        PID_DM_HISTORY => {
            let p: DmHistoryPayload = wire::decode(payload)?;
            let _ = tx
                .send(NetEvent::DmHistory {
                    dm_id: p.dm_id,
                    messages: p
                        .messages
                        .into_iter()
                        .map(|m| ChatMsg {
                            message_id: String::new(),
                            sender_id: m.sender_id,
                            content: m.content,
                            timestamp: m.timestamp,
                            reply_to: None,
                        })
                        .collect(),
                })
                .await;
        }
        PID_FRIEND_LIST => {
            let p: FriendListPayload = wire::decode(payload)?;
            let _ = tx
                .send(NetEvent::FriendList {
                    friends: p
                        .friends
                        .into_iter()
                        .map(|f| FriendInfo {
                            user_id: f.user_id,
                            nickname: f.nickname,
                            status: f.status,
                            since: f.since,
                        })
                        .collect(),
                })
                .await;
        }
        PID_MESSAGE_REACTION_ADD => {
            let p: ReactionPayload = wire::decode(payload)?;
            let _ = tx
                .send(NetEvent::ReactionAdded {
                    channel_id: p.channel_id,
                    message_id: p.message_id,
                    user_id: p.user_id,
                    emoji: p.emoji,
                })
                .await;
        }
        PID_MESSAGE_REACTION_REMOVE => {
            let p: ReactionPayload = wire::decode(payload)?;
            let _ = tx
                .send(NetEvent::ReactionRemoved {
                    channel_id: p.channel_id,
                    message_id: p.message_id,
                    user_id: p.user_id,
                    emoji: p.emoji,
                })
                .await;
        }
        PID_MESSAGE_EDIT => {
            let p: ChatMessagePayload = wire::decode(payload)?;
            let _ = tx
                .send(NetEvent::MessageEdited {
                    channel_id: p.channel_id,
                    message_id: p.message_id,
                    content: p.content,
                    edited: p.edited,
                })
                .await;
        }
        PID_MESSAGE_DELETE => {
            let p: MessageDeletePayload = wire::decode(payload)?;
            let _ = tx
                .send(NetEvent::MessageDeleted {
                    channel_id: p.channel_id,
                    message_id: p.message_id,
                })
                .await;
        }
        PID_FRIEND_EVENT => {
            let p: FriendEventPayload = wire::decode(payload)?;
            match p.event.as_str() {
                "request" | "REQUEST_RECEIVED" => {
                    let _ = tx
                        .send(NetEvent::FriendRequested {
                            user_id: p.user_id,
                            nickname: p.nickname.unwrap_or_default(),
                        })
                        .await;
                }
                "accepted" | "REQUEST_ACCEPTED" => {
                    let _ = tx
                        .send(NetEvent::FriendAccepted {
                            user_id: p.user_id,
                            nickname: p.nickname.unwrap_or_default(),
                        })
                        .await;
                }
                "removed" | "FRIEND_REMOVED" => {
                    let _ = tx
                        .send(NetEvent::FriendRemoved { user_id: p.user_id })
                        .await;
                }
                _ => debug!("unhandled friend event: {}", p.event),
            }
        }
        PID_E2EE_DM_KEY_EXCHANGE => {
            let p: E2eeDmKeyExchangePayload = wire::decode(payload)?;
            let _ = tx
                .send(NetEvent::E2eeDmKeyExchange {
                    dm_id: p.dm_id,
                    e2ee_public_key: p.e2ee_public_key,
                })
                .await;
        }
        PID_E2EE_DM_KEY_EXCHANGE_ACK => {
            let p: E2eeDmKeyExchangeAckPayload = wire::decode(payload)?;
            let _ = tx
                .send(NetEvent::E2eeDmKeyExchangeAck { dm_id: p.dm_id })
                .await;
        }
        PID_E2EE_DM_MESSAGE => {
            let p: E2eeDmMessagePayload = wire::decode(payload)?;
            let _ = tx
                .send(NetEvent::E2eeDmMessage {
                    dm_id: p.dm_id,
                    sender_id: p.sender_id,
                    ciphertext: p.ciphertext,
                    timestamp: p.timestamp,
                })
                .await;
        }
        PID_E2EE_DM_HISTORY => {
            let p: E2eeDmHistoryPayload = wire::decode(payload)?;
            let _ = tx
                .send(NetEvent::E2eeDmHistory {
                    dm_id: p.dm_id,
                    messages: p.messages,
                })
                .await;
        }
        _ => {}
    }
    Ok(())
}
