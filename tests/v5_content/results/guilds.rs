use vnox_client::proto::types::{NetCommand, NetEvent};
use vnox_client::proto::v5::{self, server_frame};

fn member(id: &str) -> v5::GuildMemberInfo {
    v5::GuildMemberInfo {
        user_id: id.into(),
        nickname: "Member".into(),
        ..Default::default()
    }
}

#[tokio::test]
async fn guild_and_role_results_map_to_existing_events() {
    let mut h = crate::support::Harness::new();
    let frame = h
        .send(&NetCommand::GuildCreate {
            name: "Guild".into(),
        })
        .await;
    let event = h
        .respond(
            frame.request_id,
            server_frame::Body::CreateGuildResult(v5::CreateGuildResult {
                guild: Some(v5::GuildInfo {
                    id: "g".into(),
                    owner_id: "owner".into(),
                    name: "Guild".into(),
                    member_count: 3,
                    created_at: 0,
                }),
            }),
        )
        .await
        .unwrap();
    assert!(matches!(
        event,
        NetEvent::GuildCreated { guild_id, name, owner_id }
            if guild_id == "g" && name == "Guild" && owner_id == "owner"
    ));

    let frame = h
        .send(&NetCommand::GuildDelete {
            guild_id: "g".into(),
        })
        .await;
    let event = h
        .respond(
            frame.request_id,
            server_frame::Body::DeleteGuildResult(v5::DeleteGuildResult {
                guild_id: "g".into(),
            }),
        )
        .await
        .unwrap();
    assert!(matches!(event, NetEvent::GuildDeleted { guild_id } if guild_id == "g"));

    let frame = h.send(&NetCommand::GuildList).await;
    let event = h
        .respond(
            frame.request_id,
            server_frame::Body::ListGuildsResult(v5::ListGuildsResult {
                guilds: vec![v5::GuildInfo {
                    id: "g".into(),
                    name: "Guild".into(),
                    owner_id: "owner".into(),
                    member_count: 2,
                    created_at: 0,
                }],
            }),
        )
        .await
        .unwrap();
    match event {
        NetEvent::GuildList { guilds } => {
            assert_eq!(guilds.len(), 1);
            assert_eq!(guilds[0].guild_id, "g");
            assert_eq!(guilds[0].member_count, 2);
        }
        other => panic!("unexpected {other:?}"),
    }

    let frame = h
        .send(&NetCommand::GuildMemberKick {
            guild_id: "g".into(),
            user_id: "u".into(),
        })
        .await;
    let event = h
        .respond(
            frame.request_id,
            server_frame::Body::KickGuildMemberResult(v5::KickGuildMemberResult {
                guild_id: "g".into(),
                user_id: "u".into(),
            }),
        )
        .await
        .unwrap();
    assert!(matches!(
        event,
        NetEvent::GuildMemberKicked { guild_id, user_id } if guild_id == "g" && user_id == "u"
    ));

    let frame = h
        .send(&NetCommand::RoleCreate {
            guild_id: "g".into(),
            name: "Mod".into(),
            color: Some("#fff".into()),
            permissions: Some(1),
        })
        .await;
    let event = h
        .respond(
            frame.request_id,
            server_frame::Body::CreateRoleResult(v5::CreateRoleResult {
                id: "r".into(),
                guild_id: "g".into(),
                name: "Mod".into(),
                color: Some("#fff".into()),
                permissions: vec![v5::Permission::CreateInvite as i32],
            }),
        )
        .await
        .unwrap();
    assert!(matches!(
        event,
        NetEvent::RoleCreated { role_id, guild_id, name }
            if role_id == "r" && guild_id == "g" && name == "Mod"
    ));

    let frame = h
        .send(&NetCommand::RoleDelete {
            guild_id: "g".into(),
            role_id: "r".into(),
        })
        .await;
    let event = h
        .respond(
            frame.request_id,
            server_frame::Body::DeleteRoleResult(v5::DeleteRoleResult {
                guild_id: "g".into(),
                role_id: "r".into(),
            }),
        )
        .await
        .unwrap();
    assert!(matches!(
        event,
        NetEvent::RoleDeleted { role_id, guild_id } if role_id == "r" && guild_id == "g"
    ));

    let frame = h
        .send(&NetCommand::GuildRoleListFetch {
            guild_id: "g".into(),
        })
        .await;
    let event = h
        .respond(
            frame.request_id,
            server_frame::Body::ListGuildRolesResult(v5::ListGuildRolesResult {
                guild_id: "g".into(),
                roles: vec![v5::RoleInfo {
                    id: "r".into(),
                    guild_id: "g".into(),
                    name: "Mod".into(),
                    color: "#fff".into(),
                    permissions: vec![v5::Permission::ManageGuild as i32],
                    position: 1,
                }],
            }),
        )
        .await
        .unwrap();
    assert!(matches!(
        event,
        NetEvent::GuildRoleList { guild_id, roles }
            if guild_id == "g" && roles.len() == 1 && roles[0].id == "r"
    ));
}

#[tokio::test]
async fn results_correlate_by_request_id_and_ignore_unrelated_ids() {
    let mut h = crate::support::Harness::new();
    let first = h.send(&NetCommand::GuildList).await;
    let second = h
        .send(&NetCommand::GuildMemberListFetch {
            guild_id: "g".into(),
        })
        .await;
    assert!(second.request_id > first.request_id);
    assert!(
        h.respond(
            9999,
            server_frame::Body::ListGuildsResult(v5::ListGuildsResult { guilds: vec![] }),
        )
        .await
        .is_none()
    );
    let event = h
        .respond(
            second.request_id,
            server_frame::Body::ListGuildMembersResult(v5::ListGuildMembersResult {
                guild_id: "g".into(),
                members: vec![member("b")],
            }),
        )
        .await
        .unwrap();
    assert!(matches!(
        event,
        NetEvent::GuildMemberList { guild_id, members } if guild_id == "g" && members[0].user_id == "b"
    ));
    let event = h
        .respond(
            first.request_id,
            server_frame::Body::ListGuildsResult(v5::ListGuildsResult {
                guilds: vec![v5::GuildInfo {
                    id: "g".into(),
                    name: "Guild".into(),
                    owner_id: "owner".into(),
                    member_count: 1,
                    created_at: 0,
                }],
            }),
        )
        .await
        .unwrap();
    assert!(matches!(event, NetEvent::GuildList { guilds } if guilds.len() == 1));
}
