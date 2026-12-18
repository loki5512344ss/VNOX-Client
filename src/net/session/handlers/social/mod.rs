mod guild;

use crate::proto::wire;
use anyhow::Result;

use crate::crypto::identity::Identity;
use crate::proto::{framing, payloads::PID_MEDIA_CONTROL, types::NetCommand};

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
        _ => {}
    }
    Ok(())
}
