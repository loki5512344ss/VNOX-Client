use anyhow::Result;
use tokio::sync::mpsc;
use tracing::debug;

use crate::proto::payloads::{
    PID_ATTACHMENT_RESULT, PID_BLOCK_LIST, PID_BLOCK_USER, PID_CHANNEL_CREATE, PID_CHANNEL_DELETE,
    PID_CHANNEL_EDIT, PID_CHANNEL_LIST, PID_CHANNEL_STATE, PID_CHAT_HISTORY, PID_CHAT_MESSAGE,
    PID_DISCONNECT, PID_DM_HISTORY, PID_DM_MESSAGE, PID_DM_START, PID_E2EE_DM_HISTORY,
    PID_E2EE_DM_KEY_EXCHANGE, PID_E2EE_DM_KEY_EXCHANGE_ACK, PID_E2EE_DM_MESSAGE, PID_ERROR,
    PID_FORUM_CHANGED, PID_FORUM_RESULT, PID_FRIEND_EVENT, PID_FRIEND_LIST, PID_GUILD_AUDIT_LOG,
    PID_GUILD_CREATE, PID_GUILD_DELETE, PID_GUILD_LIST, PID_GUILD_MEMBER_JOIN,
    PID_GUILD_MEMBER_KICK, PID_GUILD_MEMBER_LEAVE, PID_GUILD_MEMBER_LIST, PID_GUILD_ROLE_LIST,
    PID_INVITE_ACCEPT, PID_INVITE_CREATE, PID_INVITE_DELETE, PID_MEDIA_EVENT, PID_MESSAGE_DELETE,
    PID_MESSAGE_EDIT, PID_MESSAGE_REACTION_ADD, PID_MESSAGE_REACTION_REMOVE, PID_PONG,
    PID_PRESENCE_EVENT, PID_PRESENCE_SYNC, PID_PROFILE_UPDATED, PID_READ_RECEIPT_BROADCAST,
    PID_ROLE_CREATE, PID_ROLE_DELETE, PID_TYPING_START, PID_UNBLOCK_USER, PID_USER_JOIN,
    PID_USER_LEAVE, PID_USER_ROLE_UPDATE, PID_WEBHOOK_ERROR_RESULT, PID_WEBHOOK_LIST_RESULT,
    PID_WEBHOOK_RESULT,
};
use crate::proto::types::{NetEvent, WebhookManagementResult};

mod channel;
mod dm;
mod social;

/// Phase 1 results are ignored unless negotiated on this authenticated connection.
pub async fn incoming_negotiated(
    pid: u16,
    payload: &[u8],
    tx: &mpsc::Sender<NetEvent>,
    lnex_phase1: bool,
) -> Result<()> {
    if crate::net::dm::phase1::incoming(lnex_phase1, pid, payload, tx).await? {
        return Ok(());
    }
    incoming(pid, payload, tx).await
}

pub async fn incoming(pid: u16, payload: &[u8], tx: &mpsc::Sender<NetEvent>) -> Result<()> {
    match pid {
        PID_FORUM_RESULT => {
            let _ = tx
                .send(NetEvent::ForumResult(Box::new(crate::proto::wire::decode(
                    payload,
                )?)))
                .await;
        }
        PID_FORUM_CHANGED => {
            let _ = tx
                .send(NetEvent::ForumChanged(Box::new(
                    crate::proto::wire::decode(payload)?,
                )))
                .await;
        }
        PID_PROFILE_UPDATED => {
            let _ = tx
                .send(NetEvent::ProfileUpdated(crate::proto::wire::decode(
                    payload,
                )?))
                .await;
        }
        PID_MEDIA_EVENT => {
            let event = crate::proto::wire::decode(payload)?;
            let _ = tx.send(NetEvent::MediaEvent(event)).await;
        }
        PID_WEBHOOK_RESULT => {
            let result: crate::proto::wire::WebhookResult = crate::proto::wire::decode(payload)?;
            let _ = tx
                .send(NetEvent::WebhookResult(WebhookManagementResult {
                    hook: result.hook,
                    secret: result.secret,
                    request_id: result.request_id,
                }))
                .await;
        }
        PID_WEBHOOK_ERROR_RESULT => {
            let _ = tx
                .send(NetEvent::WebhookError(crate::proto::wire::decode(payload)?))
                .await;
        }
        PID_WEBHOOK_LIST_RESULT => {
            let _ = tx
                .send(NetEvent::WebhookList(crate::proto::wire::decode(payload)?))
                .await;
        }

        PID_ATTACHMENT_RESULT
        | PID_CHANNEL_CREATE
        | PID_CHANNEL_EDIT
        | PID_CHANNEL_DELETE
        | PID_CHANNEL_LIST
        | PID_CHANNEL_STATE
        | PID_CHAT_MESSAGE
        | PID_CHAT_HISTORY
        | PID_USER_JOIN
        | PID_USER_LEAVE
        | PID_PONG
        | PID_READ_RECEIPT_BROADCAST
        | PID_ERROR
        | PID_DISCONNECT
        | PID_TYPING_START => channel::handle(pid, payload, tx).await?,

        PID_DM_START
        | PID_DM_MESSAGE
        | PID_DM_HISTORY
        | PID_FRIEND_LIST
        | PID_MESSAGE_REACTION_ADD
        | PID_MESSAGE_REACTION_REMOVE
        | PID_MESSAGE_EDIT
        | PID_MESSAGE_DELETE
        | PID_FRIEND_EVENT
        | PID_E2EE_DM_KEY_EXCHANGE
        | PID_E2EE_DM_KEY_EXCHANGE_ACK
        | PID_E2EE_DM_MESSAGE
        | PID_E2EE_DM_HISTORY => dm::handle(pid, payload, tx).await?,

        PID_BLOCK_LIST
        | PID_BLOCK_USER
        | PID_UNBLOCK_USER
        | PID_GUILD_AUDIT_LOG
        | PID_GUILD_MEMBER_LIST
        | PID_GUILD_ROLE_LIST
        | PID_GUILD_LIST
        | PID_GUILD_CREATE
        | PID_GUILD_DELETE
        | PID_GUILD_MEMBER_JOIN
        | PID_GUILD_MEMBER_LEAVE
        | PID_GUILD_MEMBER_KICK
        | PID_INVITE_CREATE
        | PID_INVITE_ACCEPT
        | PID_INVITE_DELETE
        | PID_ROLE_CREATE
        | PID_ROLE_DELETE
        | PID_USER_ROLE_UPDATE
        | PID_PRESENCE_SYNC
        | PID_PRESENCE_EVENT => social::handle(pid, payload, tx).await?,

        other => debug!("unhandled 0x{:04X}", other),
    }
    Ok(())
}
