use crate::proto::wire;
use anyhow::Result;

use crate::proto::{
    framing,
    payloads::{
        GuildAuditLogFetchPayload, GuildCreatePayload, GuildDeletePayload, GuildJoinPayload,
        GuildLeavePayload, GuildMemberKickPayload, GuildMemberListFetchPayload,
        GuildRoleListFetchPayload, InviteAcceptPayload, InviteCreatePayload, InviteDeletePayload,
        PID_GUILD_AUDIT_LOG_FETCH, PID_GUILD_CREATE, PID_GUILD_DELETE, PID_GUILD_LIST,
        PID_GUILD_MEMBER_JOIN, PID_GUILD_MEMBER_KICK, PID_GUILD_MEMBER_LEAVE,
        PID_GUILD_MEMBER_LIST_FETCH, PID_GUILD_ROLE_ASSIGN, PID_GUILD_ROLE_LIST_FETCH,
        PID_GUILD_ROLE_UNASSIGN, PID_INVITE_ACCEPT, PID_INVITE_CREATE, PID_INVITE_DELETE,
        PID_ROLE_CREATE, PID_ROLE_DELETE, RoleAssignPayload, RoleCreatePayload, RoleDeletePayload,
    },
    types::NetCommand,
};

pub async fn handle_cmd(
    cmd: NetCommand,
    stream: &mut (impl tokio::io::AsyncWrite + Unpin),
    seq: &mut u32,
) -> Result<()> {
    match cmd {
        NetCommand::GuildCreate { name } => {
            let payload = wire::encode(&GuildCreatePayload { name })?;
            framing::write(stream, PID_GUILD_CREATE, seq, &payload).await?;
        }
        NetCommand::GuildDelete { guild_id } => {
            let payload = wire::encode(&GuildDeletePayload { guild_id })?;
            framing::write(stream, PID_GUILD_DELETE, seq, &payload).await?;
        }
        NetCommand::GuildList => {
            framing::write(stream, PID_GUILD_LIST, seq, b"").await?;
        }
        NetCommand::GuildJoin {
            guild_id,
            invite_code,
        } => {
            if let Some(code) = invite_code {
                let payload = wire::encode(&InviteAcceptPayload {
                    code,
                    ..Default::default()
                })?;
                framing::write(stream, PID_INVITE_ACCEPT, seq, &payload).await?;
            } else {
                let payload = wire::encode(&GuildJoinPayload { guild_id })?;
                framing::write(stream, PID_GUILD_MEMBER_JOIN, seq, &payload).await?;
            }
        }
        NetCommand::GuildLeave { guild_id } => {
            let payload = wire::encode(&GuildLeavePayload {
                guild_id,
                user_id: String::new(),
            })?;
            framing::write(stream, PID_GUILD_MEMBER_LEAVE, seq, &payload).await?;
        }
        NetCommand::InviteCreate {
            guild_id,
            max_uses,
            expires_in_seconds,
        } => {
            let payload = wire::encode(&InviteCreatePayload {
                guild_id,
                max_uses,
                expires_in_seconds,
            })?;
            framing::write(stream, PID_INVITE_CREATE, seq, &payload).await?;
        }
        NetCommand::InviteAccept { code } => {
            let payload = wire::encode(&InviteAcceptPayload {
                code,
                ..Default::default()
            })?;
            framing::write(stream, PID_INVITE_ACCEPT, seq, &payload).await?;
        }
        NetCommand::InviteDelete {
            guild_id,
            invite_id,
        } => {
            let payload = wire::encode(&InviteDeletePayload {
                guild_id,
                invite_id,
            })?;
            framing::write(stream, PID_INVITE_DELETE, seq, &payload).await?;
        }
        NetCommand::RoleCreate {
            guild_id,
            name,
            color,
            permissions,
        } => {
            let payload = wire::encode(&RoleCreatePayload {
                guild_id,
                name,
                color,
                permissions,
                id: String::new(),
            })?;
            framing::write(stream, PID_ROLE_CREATE, seq, &payload).await?;
        }
        NetCommand::RoleDelete { guild_id, role_id } => {
            let payload = wire::encode(&RoleDeletePayload { guild_id, role_id })?;
            framing::write(stream, PID_ROLE_DELETE, seq, &payload).await?;
        }
        NetCommand::GuildMemberKick { guild_id, user_id } => {
            let payload = wire::encode(&GuildMemberKickPayload { guild_id, user_id })?;
            framing::write(stream, PID_GUILD_MEMBER_KICK, seq, &payload).await?;
        }
        NetCommand::GuildAuditLogFetch { guild_id, limit } => {
            let payload = wire::encode(&GuildAuditLogFetchPayload { guild_id, limit })?;
            framing::write(stream, PID_GUILD_AUDIT_LOG_FETCH, seq, &payload).await?;
        }
        NetCommand::GuildMemberListFetch { guild_id } => {
            let payload = wire::encode(&GuildMemberListFetchPayload { guild_id })?;
            framing::write(stream, PID_GUILD_MEMBER_LIST_FETCH, seq, &payload).await?;
        }
        NetCommand::GuildRoleAssign {
            guild_id,
            user_id,
            role_id,
        } => {
            let payload = wire::encode(&RoleAssignPayload {
                guild_id,
                user_id,
                role_id,
            })?;
            framing::write(stream, PID_GUILD_ROLE_ASSIGN, seq, &payload).await?;
        }
        NetCommand::GuildRoleUnassign {
            guild_id,
            user_id,
            role_id,
        } => {
            let payload = wire::encode(&RoleAssignPayload {
                guild_id,
                user_id,
                role_id,
            })?;
            framing::write(stream, PID_GUILD_ROLE_UNASSIGN, seq, &payload).await?;
        }
        NetCommand::GuildRoleListFetch { guild_id } => {
            let payload = wire::encode(&GuildRoleListFetchPayload { guild_id })?;
            framing::write(stream, PID_GUILD_ROLE_LIST_FETCH, seq, &payload).await?;
        }
        _ => {}
    }
    Ok(())
}
