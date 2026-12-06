use crate::proto::wire;
use anyhow::Result;

use crate::proto::{
    framing,
    payloads::{
        BlockUserPayload, FriendAcceptPayload, FriendDeclinePayload, FriendRemovePayload,
        FriendRequestPayload, PID_BLOCK_LIST, PID_BLOCK_USER, PID_FRIEND_ACCEPT,
        PID_FRIEND_DECLINE, PID_FRIEND_LIST, PID_FRIEND_REMOVE, PID_FRIEND_REQUEST,
        PID_PRESENCE_UPDATE, PID_UNBLOCK_USER, PresenceUpdatePayload, UnblockUserPayload,
    },
    types::NetCommand,
};

pub async fn handle_cmd(
    cmd: NetCommand,
    stream: &mut (impl tokio::io::AsyncWrite + Unpin),
    seq: &mut u32,
) -> Result<()> {
    match cmd {
        NetCommand::PresenceUpdate {
            status,
            custom_status: _,
            activity,
            activity_text,
        } => {
            let payload = wire::encode(&PresenceUpdatePayload {
                status,
                activity_type: activity,
                activity_text,
            })?;
            framing::write(stream, PID_PRESENCE_UPDATE, seq, &payload).await?;
        }
        NetCommand::FriendRequest { target_user_id } => {
            let payload = wire::encode(&FriendRequestPayload {
                to_user_id: target_user_id,
            })?;
            framing::write(stream, PID_FRIEND_REQUEST, seq, &payload).await?;
        }
        NetCommand::FriendAccept { user_id } => {
            let payload = wire::encode(&FriendAcceptPayload {
                from_user_id: user_id,
            })?;
            framing::write(stream, PID_FRIEND_ACCEPT, seq, &payload).await?;
        }
        NetCommand::FriendDecline { user_id } => {
            let payload = wire::encode(&FriendDeclinePayload {
                from_user_id: user_id,
            })?;
            framing::write(stream, PID_FRIEND_DECLINE, seq, &payload).await?;
        }
        NetCommand::FriendRemove { user_id } => {
            let payload = wire::encode(&FriendRemovePayload { user_id })?;
            framing::write(stream, PID_FRIEND_REMOVE, seq, &payload).await?;
        }
        NetCommand::FriendList => {
            framing::write(stream, PID_FRIEND_LIST, seq, b"").await?;
        }
        NetCommand::BlockUser { user_id } => {
            let payload = wire::encode(&BlockUserPayload { user_id })?;
            framing::write(stream, PID_BLOCK_USER, seq, &payload).await?;
        }
        NetCommand::UnblockUser { user_id } => {
            let payload = wire::encode(&UnblockUserPayload { user_id })?;
            framing::write(stream, PID_UNBLOCK_USER, seq, &payload).await?;
        }
        NetCommand::BlockList => {
            framing::write(stream, PID_BLOCK_LIST, seq, b"").await?;
        }
        _ => {}
    }
    Ok(())
}
