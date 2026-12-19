use vnox_client::proto::types::{NetCommand, NetEvent};
use vnox_client::proto::v5::{self, server_frame};

fn member(id: &str) -> v5::GuildMemberInfo {
    v5::GuildMemberInfo {
        user_id: id.into(),
        nickname: "Member".into(),
        joined_at: 10,
        role_color: "#fff".into(),
        role_name: "Mod".into(),
        is_owner: false,
    }
}

#[tokio::test]
async fn invite_audit_and_member_results_map_to_existing_events() {
    let mut h = crate::support::Harness::new();
    let frame = h
        .send(&NetCommand::InviteCreate {
            guild_id: "g".into(),
            max_uses: Some(5),
            expires_in_seconds: Some(60),
        })
        .await;
    let event = h
        .respond(
            frame.request_id,
            server_frame::Body::CreateInviteResult(v5::CreateInviteResult {
                invite: Some(v5::InviteInfo {
                    id: "i".into(),
                    guild_id: "g".into(),
                    guild_name: "Guild".into(),
                    code: "abc".into(),
                    creator_id: "owner".into(),
                    max_uses: Some(5),
                    uses: 0,
                    expires_at: Some(100),
                    created_at: 10,
                }),
            }),
        )
        .await
        .unwrap();
    assert!(matches!(
        event,
        NetEvent::InviteCreated { id, code, max_uses, .. }
            if id == "i" && code == "abc" && max_uses == Some(5)
    ));

    let frame = h
        .send(&NetCommand::InviteAccept { code: "abc".into() })
        .await;
    let event = h
        .respond(
            frame.request_id,
            server_frame::Body::AcceptInviteResult(v5::AcceptInviteResult {
                code: "abc".into(),
                guild_id: "g".into(),
                guild_name: "Guild".into(),
            }),
        )
        .await
        .unwrap();
    assert!(matches!(
        event,
        NetEvent::InviteAccepted { guild_id, guild_name } if guild_id == "g" && guild_name == "Guild"
    ));

    let frame = h
        .send(&NetCommand::InviteDelete {
            guild_id: "g".into(),
            invite_id: "i".into(),
        })
        .await;
    let event = h
        .respond(
            frame.request_id,
            server_frame::Body::DeleteInviteResult(v5::DeleteInviteResult {
                guild_id: "g".into(),
                invite_id: "i".into(),
            }),
        )
        .await
        .unwrap();
    assert!(matches!(
        event,
        NetEvent::InviteDeleted { guild_id, invite_id } if guild_id == "g" && invite_id == "i"
    ));

    let frame = h
        .send(&NetCommand::GuildAuditLogFetch {
            guild_id: "g".into(),
            limit: 5,
        })
        .await;
    let event = h
        .respond(
            frame.request_id,
            server_frame::Body::GetGuildAuditLogResult(v5::GetGuildAuditLogResult {
                guild_id: "g".into(),
                entries: vec![v5::AuditLogEntry {
                    id: "a".into(),
                    guild_id: "g".into(),
                    actor_id: "owner".into(),
                    action: v5::AuditAction::RoleCreate as i32,
                    target_id: Some("r".into()),
                    target_type: v5::AuditTargetType::Role as i32,
                    reason: None,
                    created_at: 5,
                }],
            }),
        )
        .await
        .unwrap();
    assert!(matches!(
        event,
        NetEvent::GuildAuditLog { guild_id, entries }
            if guild_id == "g" && entries.len() == 1 && entries[0].id == "a"
    ));

    let frame = h
        .send(&NetCommand::GuildMemberListFetch {
            guild_id: "g".into(),
        })
        .await;
    let event = h
        .respond(
            frame.request_id,
            server_frame::Body::ListGuildMembersResult(v5::ListGuildMembersResult {
                guild_id: "g".into(),
                members: vec![member("u")],
            }),
        )
        .await
        .unwrap();
    assert!(matches!(
        event,
        NetEvent::GuildMemberList { guild_id, members }
            if guild_id == "g" && members.len() == 1 && members[0].user_id == "u"
    ));
}
