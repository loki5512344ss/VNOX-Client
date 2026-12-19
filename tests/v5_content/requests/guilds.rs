use vnox_client::proto::types::NetCommand;
use vnox_client::proto::v5::{self, client_frame::Body as Out};

#[tokio::test]
async fn content_guild_role_invite_and_member_requests_use_typed_v5_bodies() {
    let mut h = crate::support::Harness::new();
    let cases: Vec<(NetCommand, Out)> = vec![
        (
            NetCommand::GuildCreate {
                name: "Guild".into(),
            },
            Out::CreateGuild(v5::CreateGuild {
                name: "Guild".into(),
            }),
        ),
        (
            NetCommand::GuildDelete {
                guild_id: "g".into(),
            },
            Out::DeleteGuild(v5::DeleteGuild {
                guild_id: "g".into(),
            }),
        ),
        (NetCommand::GuildList, Out::ListGuilds(v5::ListGuilds {})),
        (
            NetCommand::GuildJoin {
                guild_id: "g".into(),
                invite_code: None,
            },
            Out::JoinGuild(v5::JoinGuild {
                guild_id: "g".into(),
            }),
        ),
        (
            NetCommand::GuildJoin {
                guild_id: "g".into(),
                invite_code: Some("code".into()),
            },
            Out::AcceptInvite(v5::AcceptInvite {
                code: "code".into(),
            }),
        ),
        (
            NetCommand::GuildLeave {
                guild_id: "g".into(),
            },
            Out::LeaveGuild(v5::LeaveGuild {
                guild_id: "g".into(),
                user_id: String::new(),
            }),
        ),
        (
            NetCommand::GuildMemberKick {
                guild_id: "g".into(),
                user_id: "u".into(),
            },
            Out::KickGuildMember(v5::KickGuildMember {
                guild_id: "g".into(),
                user_id: "u".into(),
            }),
        ),
        (
            NetCommand::RoleCreate {
                guild_id: "g".into(),
                name: "Mod".into(),
                color: Some("#fff".into()),
                permissions: Some((1 << 0) | (1 << 5) | (1 << 63)),
            },
            Out::CreateRole(v5::CreateRole {
                guild_id: "g".into(),
                name: "Mod".into(),
                color: Some("#fff".into()),
                permissions: vec![
                    v5::Permission::CreateInvite as i32,
                    v5::Permission::ManageGuild as i32,
                    v5::Permission::Administrator as i32,
                ],
            }),
        ),
        (
            NetCommand::RoleDelete {
                guild_id: "g".into(),
                role_id: "r".into(),
            },
            Out::DeleteRole(v5::DeleteRole {
                guild_id: "g".into(),
                role_id: "r".into(),
            }),
        ),
        (
            NetCommand::GuildRoleAssign {
                guild_id: "g".into(),
                user_id: "u".into(),
                role_id: "r".into(),
            },
            Out::AssignRole(v5::AssignRole {
                guild_id: "g".into(),
                user_id: "u".into(),
                role_id: "r".into(),
            }),
        ),
        (
            NetCommand::GuildRoleUnassign {
                guild_id: "g".into(),
                user_id: "u".into(),
                role_id: "r".into(),
            },
            Out::UnassignRole(v5::UnassignRole {
                guild_id: "g".into(),
                user_id: "u".into(),
                role_id: "r".into(),
            }),
        ),
        (
            NetCommand::GuildRoleListFetch {
                guild_id: "g".into(),
            },
            Out::ListGuildRoles(v5::ListGuildRoles {
                guild_id: "g".into(),
            }),
        ),
        (
            NetCommand::InviteCreate {
                guild_id: "g".into(),
                max_uses: Some(5),
                expires_in_seconds: Some(60),
            },
            Out::CreateInvite(v5::CreateInvite {
                guild_id: "g".into(),
                max_uses: Some(5),
                expires_in_seconds: Some(60),
            }),
        ),
        (
            NetCommand::InviteAccept { code: "abc".into() },
            Out::AcceptInvite(v5::AcceptInvite { code: "abc".into() }),
        ),
        (
            NetCommand::InviteDelete {
                guild_id: "g".into(),
                invite_id: "i".into(),
            },
            Out::DeleteInvite(v5::DeleteInvite {
                guild_id: "g".into(),
                invite_id: "i".into(),
            }),
        ),
        (
            NetCommand::GuildAuditLogFetch {
                guild_id: "g".into(),
                limit: 20,
            },
            Out::GetGuildAuditLog(v5::GetGuildAuditLog {
                guild_id: "g".into(),
                limit: 20,
            }),
        ),
        (
            NetCommand::GuildMemberListFetch {
                guild_id: "g".into(),
            },
            Out::ListGuildMembers(v5::ListGuildMembers {
                guild_id: "g".into(),
            }),
        ),
    ];
    for (index, (command, expected)) in cases.into_iter().enumerate() {
        let frame = h.send(&command).await;
        assert_eq!(frame.request_id, index as u64 + 1);
        assert_eq!(frame.body, Some(expected), "command {index} mismatch");
        assert!(!matches!(frame.body, Some(Out::Legacy(_))));
    }
}
