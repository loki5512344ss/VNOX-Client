use vnox_client::proto::types::{NetCommand, NetEvent};
use vnox_client::proto::v5::{self, server_frame};

#[tokio::test]
async fn join_leave_and_role_assign_results_keep_legacy_semantics() {
    let mut h = crate::support::Harness::new();
    let frame = h
        .send(&NetCommand::GuildJoin {
            guild_id: "g".into(),
            invite_code: None,
        })
        .await;
    let event = h
        .respond(
            frame.request_id,
            server_frame::Body::JoinGuildResult(v5::JoinGuildResult {
                guild_id: "g".into(),
            }),
        )
        .await
        .unwrap();
    assert!(
        matches!(event, NetEvent::GuildMemberJoined { guild_id, user_id, nickname }
        if guild_id == "g" && user_id.is_empty() && nickname.is_empty())
    );
    let frame = h
        .send(&NetCommand::GuildLeave {
            guild_id: "g".into(),
        })
        .await;
    let event = h
        .respond(
            frame.request_id,
            server_frame::Body::LeaveGuildResult(v5::LeaveGuildResult {
                guild_id: "g".into(),
                user_id: "u".into(),
            }),
        )
        .await
        .unwrap();
    assert!(
        matches!(event, NetEvent::GuildMemberLeft { guild_id, user_id }
        if guild_id == "g" && user_id == "u")
    );
    let frame = h
        .send(&NetCommand::GuildRoleAssign {
            guild_id: "g".into(),
            user_id: "u".into(),
            role_id: "r".into(),
        })
        .await;
    assert!(
        h.respond(
            frame.request_id,
            server_frame::Body::AssignRoleResult(v5::AssignRoleResult {
                guild_id: "g".into(),
                user_id: "u".into(),
                role_id: "r".into(),
            })
        )
        .await
        .is_none()
    );
    let frame = h
        .send(&NetCommand::GuildRoleUnassign {
            guild_id: "g".into(),
            user_id: "u".into(),
            role_id: "r".into(),
        })
        .await;
    assert!(
        h.respond(
            frame.request_id,
            server_frame::Body::UnassignRoleResult(v5::UnassignRoleResult {
                guild_id: "g".into(),
                user_id: "u".into(),
                role_id: "r".into(),
            })
        )
        .await
        .is_none()
    );
}

#[tokio::test]
async fn permission_bits_map_to_wire_enum_values_and_audit_entries_keep_fields() {
    let mut h = crate::support::Harness::new();
    let all = ((1u64 << 12) - 1) | (1u64 << 63);
    let frame = h
        .send(&NetCommand::RoleCreate {
            guild_id: "g".into(),
            name: "All".into(),
            color: None,
            permissions: Some(all),
        })
        .await;
    let Some(v5::client_frame::Body::CreateRole(role)) = frame.body else {
        panic!("expected CreateRole");
    };
    let expected = [
        v5::Permission::CreateInvite,
        v5::Permission::KickMembers,
        v5::Permission::BanMembers,
        v5::Permission::ManageChannels,
        v5::Permission::ManageRoles,
        v5::Permission::ManageGuild,
        v5::Permission::MessageSend,
        v5::Permission::MessageManage,
        v5::Permission::VoiceSpeak,
        v5::Permission::VoiceMute,
        v5::Permission::VoiceDeafen,
        v5::Permission::ManageWebhooks,
        v5::Permission::Administrator,
    ]
    .map(|p| p as i32)
    .to_vec();
    assert_eq!(role.permissions, expected);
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
                    actor_id: "u".into(),
                    action: v5::AuditAction::RoleUnassign as i32,
                    target_id: Some("t".into()),
                    target_type: v5::AuditTargetType::User as i32,
                    reason: Some("why".into()),
                    created_at: 7,
                }],
            }),
        )
        .await
        .unwrap();
    assert!(
        matches!(event, NetEvent::GuildAuditLog { guild_id, entries }
        if guild_id == "g" && entries.len() == 1
            && entries[0].action == v5::AuditAction::RoleUnassign as i32
            && entries[0].target_type == v5::AuditTargetType::User as i32
            && entries[0].target_id.as_deref() == Some("t")
            && entries[0].reason.as_deref() == Some("why"))
    );
}
