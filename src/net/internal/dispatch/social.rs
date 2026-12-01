use crate::net::wire;
use anyhow::Result;
use tokio::sync::mpsc;

use super::super::super::payloads::{
    BlockListPayload, GuildAuditLogPayload, GuildDeletePayload, GuildInfoPayload, GuildListPayload,
    GuildMemberListPayload, GuildRoleListPayload, InviteDeletePayload, InviteInfoPayload,
    PID_BLOCK_LIST, PID_BLOCK_USER, PID_GUILD_AUDIT_LOG, PID_GUILD_CREATE, PID_GUILD_DELETE,
    PID_GUILD_LIST, PID_GUILD_MEMBER_JOIN, PID_GUILD_MEMBER_KICK, PID_GUILD_MEMBER_LEAVE,
    PID_GUILD_MEMBER_LIST, PID_GUILD_ROLE_LIST, PID_INVITE_ACCEPT, PID_INVITE_CREATE,
    PID_INVITE_DELETE, PID_PRESENCE_EVENT, PID_PRESENCE_SYNC, PID_ROLE_CREATE, PID_ROLE_DELETE,
    PID_UNBLOCK_USER, PID_USER_ROLE_UPDATE, PresenceEventPayload, PresenceSyncPayload,
    RoleDeletePayload, UserRoleUpdatePayload,
};
use super::super::super::types::{GuildInfo, NetEvent, PresenceInfo};

pub async fn handle(pid: u16, payload: &[u8], tx: &mpsc::Sender<NetEvent>) -> Result<()> {
    match pid {
        PID_GUILD_LIST => {
            let p: GuildListPayload = wire::decode(payload)?;
            let _ = tx
                .send(NetEvent::GuildList {
                    guilds: p
                        .guilds
                        .into_iter()
                        .map(|g| GuildInfo {
                            guild_id: g.id,
                            name: g.name,
                            owner_id: g.owner_id,
                            icon_url: None,
                            member_count: g.member_count.clamp(0, u32::MAX as i64) as u32,
                        })
                        .collect(),
                })
                .await;
        }
        PID_GUILD_CREATE => {
            let p: GuildInfoPayload = wire::decode(payload)?;
            let _ = tx
                .send(NetEvent::GuildCreated {
                    guild_id: p.id,
                    name: p.name,
                    owner_id: p.owner_id,
                })
                .await;
        }
        PID_GUILD_DELETE => {
            let p: GuildDeletePayload = wire::decode(payload)?;
            let _ = tx
                .send(NetEvent::GuildDeleted {
                    guild_id: p.guild_id,
                })
                .await;
        }
        PID_GUILD_MEMBER_JOIN => {
            let p: crate::net::wire::GuildMemberJoin = wire::decode(payload)?;
            let _ = tx
                .send(NetEvent::GuildMemberJoined {
                    guild_id: p.guild_id,
                    user_id: String::new(),
                    nickname: String::new(),
                })
                .await;
        }
        PID_GUILD_MEMBER_LEAVE => {
            let p: crate::net::wire::GuildMemberLeave = wire::decode(payload)?;
            let _ = tx
                .send(NetEvent::GuildMemberLeft {
                    guild_id: p.guild_id,
                    user_id: p.user_id,
                })
                .await;
        }
        PID_USER_ROLE_UPDATE => {
            let p: UserRoleUpdatePayload = wire::decode(payload)?;
            let _ = tx
                .send(NetEvent::UserColor {
                    user_id: p.user_id,
                    color: p.color,
                })
                .await;
        }
        PID_PRESENCE_SYNC => {
            let p: PresenceSyncPayload = wire::decode(payload)?;
            let _ = tx
                .send(NetEvent::PresenceSync {
                    presences: p
                        .presences
                        .into_iter()
                        .map(|p| PresenceInfo {
                            user_id: p.user_id,
                            status: p.status,
                            custom_status: None,
                            activity: p.activity_type,
                            activity_text: p.activity_text,
                        })
                        .collect(),
                })
                .await;
        }
        PID_PRESENCE_EVENT => {
            let p: PresenceEventPayload = wire::decode(payload)?;
            let _ = tx
                .send(NetEvent::PresenceUpdated {
                    user_id: p.user_id,
                    status: p.status,
                    custom_status: None,
                    activity: p.activity_type,
                })
                .await;
        }
        PID_GUILD_MEMBER_KICK => {
            let p: crate::net::wire::GuildMemberKick = wire::decode(payload)?;
            let _ = tx
                .send(NetEvent::GuildMemberKicked {
                    guild_id: p.guild_id,
                    user_id: p.user_id,
                })
                .await;
        }
        PID_INVITE_CREATE => {
            let p: InviteInfoPayload = wire::decode(payload)?;
            let _ = tx
                .send(NetEvent::InviteCreated {
                    id: p.id,
                    guild_id: p.guild_id,
                    guild_name: p.guild_name,
                    code: p.code,
                    creator_id: p.creator_id,
                    max_uses: p.max_uses,
                    uses: p.uses,
                    expires_at: p.expires_at,
                    created_at: p.created_at,
                })
                .await;
        }
        PID_INVITE_ACCEPT => {
            let p: crate::net::wire::InviteAccept = wire::decode(payload)?;
            let _ = tx
                .send(NetEvent::InviteAccepted {
                    guild_id: p.guild_id,
                    guild_name: p.guild_name,
                })
                .await;
        }
        PID_INVITE_DELETE => {
            let p: InviteDeletePayload = wire::decode(payload)?;
            let _ = tx
                .send(NetEvent::InviteDeleted {
                    guild_id: p.guild_id,
                    invite_id: p.invite_id,
                })
                .await;
        }
        PID_ROLE_CREATE => {
            let p: crate::net::wire::RoleCreate = wire::decode(payload)?;
            let _ = tx
                .send(NetEvent::RoleCreated {
                    role_id: p.id,
                    guild_id: p.guild_id,
                    name: p.name,
                })
                .await;
        }
        PID_ROLE_DELETE => {
            let p: RoleDeletePayload = wire::decode(payload)?;
            let _ = tx
                .send(NetEvent::RoleDeleted {
                    role_id: p.role_id,
                    guild_id: p.guild_id,
                })
                .await;
        }
        PID_GUILD_AUDIT_LOG => {
            let p: GuildAuditLogPayload = wire::decode(payload)?;
            let _ = tx
                .send(NetEvent::GuildAuditLog {
                    guild_id: p.guild_id,
                    entries: p.entries,
                })
                .await;
        }
        PID_GUILD_MEMBER_LIST => {
            let p: GuildMemberListPayload = wire::decode(payload)?;
            let _ = tx
                .send(NetEvent::GuildMemberList {
                    guild_id: p.guild_id,
                    members: p.members,
                })
                .await;
        }
        PID_GUILD_ROLE_LIST => {
            let p: GuildRoleListPayload = wire::decode(payload)?;
            let _ = tx
                .send(NetEvent::GuildRoleList {
                    guild_id: p.guild_id,
                    roles: p.roles,
                })
                .await;
        }
        PID_BLOCK_LIST => {
            let p: BlockListPayload = wire::decode(payload)?;
            let _ = tx.send(NetEvent::BlockList { blocked: p.blocked }).await;
        }
        PID_BLOCK_USER | PID_UNBLOCK_USER => {
            let p: crate::net::wire::SimpleResponse = wire::decode(payload)?;
            if p.ok {
                let user_id = p.user_id.unwrap_or_default();
                let event = if pid == PID_BLOCK_USER {
                    NetEvent::BlockedUser { user_id }
                } else {
                    NetEvent::UnblockedUser { user_id }
                };
                let _ = tx.send(event).await;
            }
        }
        _ => {}
    }
    Ok(())
}
