//! LNEx v5 guild, role, invite, audit and membership bodies.
use super::Pending;
use crate::proto::{
    types::{GuildInfo, NetCommand, NetEvent},
    v5::{self, client_frame::Body as Out, server_frame::Body as In},
};

pub(super) fn command_body(command: &NetCommand) -> Option<(Out, Pending)> {
    use NetCommand as Cmd;
    let pair = match command {
        Cmd::GuildCreate { name } => (
            Out::CreateGuild(v5::CreateGuild { name: name.clone() }),
            Pending::CreateGuild,
        ),
        Cmd::GuildDelete { guild_id } => (
            Out::DeleteGuild(v5::DeleteGuild {
                guild_id: guild_id.clone(),
            }),
            Pending::DeleteGuild,
        ),
        Cmd::GuildList => (Out::ListGuilds(v5::ListGuilds {}), Pending::GuildList),
        Cmd::GuildJoin {
            guild_id,
            invite_code,
        } => match invite_code {
            Some(code) => (
                Out::AcceptInvite(v5::AcceptInvite { code: code.clone() }),
                Pending::AcceptInvite,
            ),
            None => (
                Out::JoinGuild(v5::JoinGuild {
                    guild_id: guild_id.clone(),
                }),
                Pending::JoinGuild,
            ),
        },
        Cmd::GuildLeave { guild_id } => (
            Out::LeaveGuild(v5::LeaveGuild {
                guild_id: guild_id.clone(),
                user_id: String::new(),
            }),
            Pending::LeaveGuild,
        ),
        Cmd::InviteCreate {
            guild_id,
            max_uses,
            expires_in_seconds,
        } => (
            Out::CreateInvite(v5::CreateInvite {
                guild_id: guild_id.clone(),
                max_uses: *max_uses,
                expires_in_seconds: *expires_in_seconds,
            }),
            Pending::CreateInvite,
        ),
        Cmd::InviteAccept { code } => (
            Out::AcceptInvite(v5::AcceptInvite { code: code.clone() }),
            Pending::AcceptInvite,
        ),
        Cmd::InviteDelete {
            guild_id,
            invite_id,
        } => (
            Out::DeleteInvite(v5::DeleteInvite {
                guild_id: guild_id.clone(),
                invite_id: invite_id.clone(),
            }),
            Pending::DeleteInvite,
        ),
        Cmd::RoleCreate {
            guild_id,
            name,
            color,
            permissions,
        } => (
            Out::CreateRole(v5::CreateRole {
                guild_id: guild_id.clone(),
                name: name.clone(),
                color: color.clone(),
                permissions: super::permissions_wire(*permissions),
            }),
            Pending::CreateRole,
        ),
        Cmd::RoleDelete { guild_id, role_id } => (
            Out::DeleteRole(v5::DeleteRole {
                guild_id: guild_id.clone(),
                role_id: role_id.clone(),
            }),
            Pending::DeleteRole,
        ),
        Cmd::GuildMemberKick { guild_id, user_id } => (
            Out::KickGuildMember(v5::KickGuildMember {
                guild_id: guild_id.clone(),
                user_id: user_id.clone(),
            }),
            Pending::KickGuildMember,
        ),
        Cmd::GuildAuditLogFetch { guild_id, limit } => (
            Out::GetGuildAuditLog(v5::GetGuildAuditLog {
                guild_id: guild_id.clone(),
                limit: *limit,
            }),
            Pending::GuildAuditLog,
        ),
        Cmd::GuildMemberListFetch { guild_id } => (
            Out::ListGuildMembers(v5::ListGuildMembers {
                guild_id: guild_id.clone(),
            }),
            Pending::GuildMemberList,
        ),
        Cmd::GuildRoleAssign {
            guild_id,
            user_id,
            role_id,
        } => (
            Out::AssignRole(v5::AssignRole {
                guild_id: guild_id.clone(),
                user_id: user_id.clone(),
                role_id: role_id.clone(),
            }),
            Pending::AssignRole,
        ),
        Cmd::GuildRoleUnassign {
            guild_id,
            user_id,
            role_id,
        } => (
            Out::UnassignRole(v5::UnassignRole {
                guild_id: guild_id.clone(),
                user_id: user_id.clone(),
                role_id: role_id.clone(),
            }),
            Pending::UnassignRole,
        ),
        Cmd::GuildRoleListFetch { guild_id } => (
            Out::ListGuildRoles(v5::ListGuildRoles {
                guild_id: guild_id.clone(),
            }),
            Pending::GuildRoleList,
        ),
        _ => return None,
    };
    Some(pair)
}

pub(super) fn owns(kind: &Pending) -> bool {
    matches!(
        kind,
        Pending::CreateGuild
            | Pending::DeleteGuild
            | Pending::GuildList
            | Pending::JoinGuild
            | Pending::LeaveGuild
            | Pending::KickGuildMember
            | Pending::CreateRole
            | Pending::DeleteRole
            | Pending::AssignRole
            | Pending::UnassignRole
            | Pending::GuildRoleList
            | Pending::CreateInvite
            | Pending::AcceptInvite
            | Pending::DeleteInvite
            | Pending::GuildAuditLog
            | Pending::GuildMemberList
    )
}

fn guild_info(guild: v5::GuildInfo) -> GuildInfo {
    GuildInfo {
        guild_id: guild.id,
        name: guild.name,
        owner_id: guild.owner_id,
        icon_url: None,
        member_count: guild.member_count.clamp(0, u32::MAX as i64) as u32,
    }
}

pub(super) fn result_event(kind: &Pending, body: In) -> Option<Option<NetEvent>> {
    match (kind, body) {
        (Pending::CreateGuild, In::CreateGuildResult(result)) => {
            Some(result.guild.map(|guild| NetEvent::GuildCreated {
                guild_id: guild.id,
                name: guild.name,
                owner_id: guild.owner_id,
            }))
        }
        (Pending::DeleteGuild, In::DeleteGuildResult(result)) => {
            Some(Some(NetEvent::GuildDeleted {
                guild_id: result.guild_id,
            }))
        }
        (Pending::GuildList, In::ListGuildsResult(result)) => Some(Some(NetEvent::GuildList {
            guilds: result.guilds.into_iter().map(guild_info).collect(),
        })),
        (Pending::JoinGuild, In::JoinGuildResult(result)) => {
            Some(Some(NetEvent::GuildMemberJoined {
                guild_id: result.guild_id,
                user_id: String::new(),
                nickname: String::new(),
            }))
        }
        (Pending::LeaveGuild, In::LeaveGuildResult(result)) => {
            Some(Some(NetEvent::GuildMemberLeft {
                guild_id: result.guild_id,
                user_id: result.user_id,
            }))
        }
        (Pending::KickGuildMember, In::KickGuildMemberResult(result)) => {
            Some(Some(NetEvent::GuildMemberKicked {
                guild_id: result.guild_id,
                user_id: result.user_id,
            }))
        }
        (Pending::CreateRole, In::CreateRoleResult(result)) => Some(Some(NetEvent::RoleCreated {
            role_id: result.id,
            guild_id: result.guild_id,
            name: result.name,
        })),
        (Pending::DeleteRole, In::DeleteRoleResult(result)) => Some(Some(NetEvent::RoleDeleted {
            role_id: result.role_id,
            guild_id: result.guild_id,
        })),
        (Pending::AssignRole, In::AssignRoleResult(_))
        | (Pending::UnassignRole, In::UnassignRoleResult(_)) => Some(None),
        (Pending::GuildRoleList, In::ListGuildRolesResult(result)) => {
            Some(Some(NetEvent::GuildRoleList {
                guild_id: result.guild_id,
                roles: result.roles,
            }))
        }
        (Pending::CreateInvite, In::CreateInviteResult(result)) => {
            Some(result.invite.map(|invite| NetEvent::InviteCreated {
                id: invite.id,
                guild_id: invite.guild_id,
                guild_name: invite.guild_name,
                code: invite.code,
                creator_id: invite.creator_id,
                max_uses: invite.max_uses,
                uses: invite.uses,
                expires_at: invite.expires_at,
                created_at: invite.created_at,
            }))
        }
        (Pending::AcceptInvite, In::AcceptInviteResult(result)) => {
            Some(Some(NetEvent::InviteAccepted {
                guild_id: result.guild_id,
                guild_name: result.guild_name,
            }))
        }
        (Pending::DeleteInvite, In::DeleteInviteResult(result)) => {
            Some(Some(NetEvent::InviteDeleted {
                guild_id: result.guild_id,
                invite_id: result.invite_id,
            }))
        }
        (Pending::GuildAuditLog, In::GetGuildAuditLogResult(result)) => {
            Some(Some(NetEvent::GuildAuditLog {
                guild_id: result.guild_id,
                entries: result.entries,
            }))
        }
        (Pending::GuildMemberList, In::ListGuildMembersResult(result)) => {
            Some(Some(NetEvent::GuildMemberList {
                guild_id: result.guild_id,
                members: result.members,
            }))
        }
        _ => None,
    }
}

pub(super) fn push_event(body: In) -> Option<NetEvent> {
    match body {
        In::UserRoleUpdatedEvent(event) => Some(NetEvent::UserColor {
            user_id: event.user_id,
            color: event.color,
        }),
        _ => None,
    }
}
