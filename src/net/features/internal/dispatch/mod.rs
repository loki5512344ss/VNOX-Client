use anyhow::Result;
use tokio::sync::mpsc;
use tracing::debug;

use crate::proto::payloads::{
    PID_ATTACHMENT_RESULT, PID_DISCONNECT, PID_ERROR, PID_FORUM_CHANGED, PID_FORUM_RESULT,
    PID_GUILD_AUDIT_LOG, PID_GUILD_CREATE, PID_GUILD_DELETE, PID_GUILD_LIST, PID_GUILD_MEMBER_JOIN,
    PID_GUILD_MEMBER_KICK, PID_GUILD_MEMBER_LEAVE, PID_GUILD_MEMBER_LIST, PID_GUILD_ROLE_LIST,
    PID_INVITE_ACCEPT, PID_INVITE_CREATE, PID_INVITE_DELETE, PID_MEDIA_EVENT, PID_PONG,
    PID_PROFILE_UPDATED, PID_ROLE_CREATE, PID_ROLE_DELETE, PID_USER_ROLE_UPDATE,
    PID_WEBHOOK_ERROR_RESULT, PID_WEBHOOK_LIST_RESULT, PID_WEBHOOK_RESULT,
};
use crate::proto::types::{NetEvent, WebhookManagementResult};

mod channel;
mod social;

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

        PID_ATTACHMENT_RESULT | PID_PONG | PID_ERROR | PID_DISCONNECT => {
            channel::handle(pid, payload, tx).await?
        }

        PID_GUILD_AUDIT_LOG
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
        | PID_USER_ROLE_UPDATE => social::handle(pid, payload, tx).await?,

        other => debug!("unhandled 0x{:04X}", other),
    }
    Ok(())
}
