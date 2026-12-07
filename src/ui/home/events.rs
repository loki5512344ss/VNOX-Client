use crate::ui::state::UiState;
use vnox_client::proto::types::NetEvent;
pub(in crate::ui) fn social_handle(ui: &mut UiState, event: NetEvent) {
    match event {
        NetEvent::GuildAuditLog { .. } => {}
        NetEvent::GuildMemberList { guild_id, members } => {
            ui.guild_members.insert(guild_id, members);
        }
        NetEvent::GuildRoleList { .. } => {}
        NetEvent::BlockList { blocked } => {
            ui.blocked_users = blocked;
        }
        NetEvent::BlockedUser { user_id } => {
            if !ui.blocked_users.contains(&user_id) {
                ui.blocked_users.push(user_id);
            }
        }
        NetEvent::UnblockedUser { user_id } => {
            ui.blocked_users.retain(|u| u != &user_id);
        }
        NetEvent::GuildList { guilds } => {
            ui.guilds = guilds
                .into_iter()
                .map(|g| crate::ui::state::GuildState {
                    guild_id: g.guild_id,
                    name: g.name,
                    member_count: g.member_count,
                })
                .collect();
        }
        NetEvent::GuildCreated { guild_id, name, .. } => {
            ui.guilds.push(crate::ui::state::GuildState {
                guild_id: guild_id.clone(),
                name,
                member_count: 1,
            });
            ui.active_guild_id = Some(guild_id);
        }
        NetEvent::GuildDeleted { guild_id } => {
            ui.guild_members.remove(&guild_id);
            ui.guilds.retain(|g| g.guild_id != guild_id);
            if ui.active_guild_id.as_deref() == Some(&guild_id) {
                ui.active_guild_id = None;
            }
        }
        NetEvent::GuildMemberJoined {
            guild_id,
            user_id: _,
            nickname: _,
        } => {
            if let Some(g) = ui.guilds.iter_mut().find(|g| g.guild_id == guild_id) {
                g.member_count += 1;
            }
        }
        NetEvent::GuildMemberLeft {
            guild_id,
            user_id: _,
        } => {
            if let Some(g) = ui.guilds.iter_mut().find(|g| g.guild_id == guild_id) {
                g.member_count = g.member_count.saturating_sub(1);
            }
        }
        NetEvent::GuildMemberKicked {
            guild_id,
            user_id: _,
        } => {
            if let Some(g) = ui.guilds.iter_mut().find(|g| g.guild_id == guild_id) {
                g.member_count = g.member_count.saturating_sub(1);
            }
        }
        NetEvent::InviteCreated { .. } => {}
        NetEvent::InviteAccepted {
            guild_id,
            guild_name,
        } if !ui.guilds.iter().any(|g| g.guild_id == guild_id) => {
            ui.guilds.push(crate::ui::state::GuildState {
                guild_id,
                name: guild_name,
                member_count: 1,
            });
        }
        NetEvent::InviteDeleted { .. } => {}
        NetEvent::RoleCreated { .. } => {}
        NetEvent::RoleDeleted { .. } => {}
        NetEvent::FriendList { friends } => {
            ui.friends = friends
                .into_iter()
                .map(|f| crate::ui::state::FriendState {
                    user_id: f.user_id,
                    nickname: f.nickname,
                })
                .collect();
        }
        NetEvent::FriendRequested { user_id, nickname } => {
            ui.pending_friend_requests
                .push(crate::ui::state::FriendState { user_id, nickname });
        }
        NetEvent::FriendAccepted { user_id, nickname } => {
            ui.pending_friend_requests.retain(|f| f.user_id != user_id);
            if !ui.friends.iter().any(|f| f.user_id == user_id) {
                ui.friends
                    .push(crate::ui::state::FriendState { user_id, nickname });
            }
        }
        NetEvent::FriendRemoved { user_id } => {
            ui.friends.retain(|f| f.user_id != user_id);
            ui.pending_friend_requests.retain(|f| f.user_id != user_id);
        }
        _ => {}
    }
}
