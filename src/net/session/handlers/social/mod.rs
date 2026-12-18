mod guild;

use crate::proto::wire;
use anyhow::Result;

use crate::crypto::identity::Identity;
use crate::proto::{
    framing,
    payloads::{
        MessageDeletePayload, MessageEditPayload, PID_MEDIA_CONTROL, PID_MESSAGE_DELETE,
        PID_MESSAGE_EDIT, PID_MESSAGE_REACTION_ADD, PID_MESSAGE_REACTION_REMOVE, PID_TYPING_START,
        ReactionPayload, TypingStart,
    },
    types::NetCommand,
};

pub async fn handle_cmd(
    cmd: NetCommand,
    stream: &mut (impl tokio::io::AsyncWrite + Unpin),
    seq: &mut u32,
    _identity: &Identity,
) -> Result<()> {
    match cmd {
        NetCommand::MediaControl(message) => {
            framing::write(stream, PID_MEDIA_CONTROL, seq, &wire::encode(&message)?).await?;
        }
        NetCommand::Webhook { operation, request } => {
            framing::write(stream, operation.packet_id(), seq, &wire::encode(&request)?).await?;
        }
        cmd @ (NetCommand::GuildCreate { .. }
        | NetCommand::GuildDelete { .. }
        | NetCommand::GuildList
        | NetCommand::GuildJoin { .. }
        | NetCommand::GuildLeave { .. }
        | NetCommand::InviteCreate { .. }
        | NetCommand::InviteAccept { .. }
        | NetCommand::InviteDelete { .. }
        | NetCommand::RoleCreate { .. }
        | NetCommand::RoleDelete { .. }
        | NetCommand::GuildMemberKick { .. }
        | NetCommand::GuildAuditLogFetch { .. }
        | NetCommand::GuildMemberListFetch { .. }
        | NetCommand::GuildRoleAssign { .. }
        | NetCommand::GuildRoleUnassign { .. }
        | NetCommand::GuildRoleListFetch { .. }) => guild::handle_cmd(cmd, stream, seq).await?,
        NetCommand::ReactionAdd {
            channel_id,
            message_id,
            emoji,
        } => {
            let payload = wire::encode(&ReactionPayload {
                message_id,
                channel_id,
                emoji,
                user_id: String::new(),
            })?;
            framing::write(stream, PID_MESSAGE_REACTION_ADD, seq, &payload).await?;
        }
        NetCommand::ReactionRemove {
            channel_id,
            message_id,
            emoji,
        } => {
            let payload = wire::encode(&ReactionPayload {
                message_id,
                channel_id,
                emoji,
                user_id: String::new(),
            })?;
            framing::write(stream, PID_MESSAGE_REACTION_REMOVE, seq, &payload).await?;
        }
        NetCommand::MessageEdit {
            channel_id,
            message_id,
            content,
        } => {
            let payload = wire::encode(&MessageEditPayload {
                message_id,
                channel_id,
                content,
            })?;
            framing::write(stream, PID_MESSAGE_EDIT, seq, &payload).await?;
        }
        NetCommand::MessageDelete {
            channel_id,
            message_id,
        } => {
            let payload = wire::encode(&MessageDeletePayload {
                message_id,
                channel_id,
            })?;
            framing::write(stream, PID_MESSAGE_DELETE, seq, &payload).await?;
        }
        NetCommand::TypingStart { channel_id } => {
            let payload = wire::encode(&TypingStart { channel_id })?;
            framing::write(stream, PID_TYPING_START, seq, &payload).await?;
        }
        _ => {}
    }
    Ok(())
}
