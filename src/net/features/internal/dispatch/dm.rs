use crate::proto::wire;
use anyhow::Result;
use tokio::sync::mpsc;
use tracing::debug;

use crate::proto::payloads::{
    ChatMessagePayload, MessageDeletePayload, PID_MESSAGE_DELETE, PID_MESSAGE_EDIT,
    PID_MESSAGE_REACTION_ADD, PID_MESSAGE_REACTION_REMOVE, ReactionPayload,
};
use crate::proto::types::NetEvent;

pub async fn handle(pid: u16, payload: &[u8], tx: &mpsc::Sender<NetEvent>) -> Result<()> {
    match pid {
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
        _ => debug!("unhandled legacy chat event 0x{pid:04X}"),
    }
    Ok(())
}
