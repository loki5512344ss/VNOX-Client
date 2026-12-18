use vnox_client::proto::types::NetCommand;
use vnox_client::proto::v5::{
    self, PresenceActivityType, PresenceStatus, client_frame::Body as Out,
};

#[tokio::test]
async fn social_requests_use_typed_v5_bodies_with_unique_nonzero_request_ids() {
    let mut h = crate::support::Harness::new();
    let cases = [
        (
            NetCommand::DmStart {
                target_user_id: "user-b".into(),
            },
            Out::StartDm(v5::StartDm {
                target_user_id: "user-b".into(),
            }),
        ),
        (
            NetCommand::DmSend {
                dm_id: "dm-1".into(),
                content: "hello".into(),
            },
            Out::SendDm(v5::SendDm {
                dm_id: "dm-1".into(),
                content: "hello".into(),
            }),
        ),
        (
            NetCommand::DmSearch {
                dm_id: "dm-1".into(),
                query: "needle".into(),
            },
            Out::GetDmHistory(v5::GetDmHistory {
                dm_id: "dm-1".into(),
                search_query: Some("needle".into()),
                limit: None,
            }),
        ),
        (
            NetCommand::DmReadAck {
                dm_id: "dm-1".into(),
            },
            Out::AckDmRead(v5::AckDmRead {
                dm_id: "dm-1".into(),
            }),
        ),
        (
            NetCommand::E2eeDmKeyExchange {
                dm_id: "dm-1".into(),
                e2ee_public_key: vec![1; 32],
            },
            Out::ExchangeE2eeDmKey(v5::ExchangeE2eeDmKey {
                dm_id: "dm-1".into(),
                e2ee_public_key: vec![1; 32],
            }),
        ),
        (
            NetCommand::E2eeDmKeyExchangeAck {
                dm_id: "dm-1".into(),
            },
            Out::AckE2eeDmKeyExchange(v5::AckE2eeDmKeyExchange {
                dm_id: "dm-1".into(),
            }),
        ),
        (
            NetCommand::E2eeDmSend {
                dm_id: "dm-1".into(),
                ciphertext: vec![2; 16],
            },
            Out::SendE2eeDm(v5::SendE2eeDm {
                dm_id: "dm-1".into(),
                ciphertext: vec![2; 16],
            }),
        ),
        (
            NetCommand::E2eeDmHistory {
                dm_id: "dm-1".into(),
                limit: Some(10),
            },
            Out::GetE2eeDmHistory(v5::GetE2eeDmHistory {
                dm_id: "dm-1".into(),
                limit: Some(10),
            }),
        ),
        (
            NetCommand::PresenceUpdate {
                status: "dnd".into(),
                custom_status: None,
                activity: Some("playing".into()),
                activity_text: Some("chess".into()),
            },
            Out::UpdatePresence(v5::UpdatePresence {
                status: PresenceStatus::DoNotDisturb as i32,
                activity_type: PresenceActivityType::Playing as i32,
                activity_text: Some("chess".into()),
            }),
        ),
        (
            NetCommand::FriendRequest {
                target_user_id: "user-b".into(),
            },
            Out::RequestFriend(v5::RequestFriend {
                to_user_id: "user-b".into(),
            }),
        ),
        (
            NetCommand::FriendAccept {
                user_id: "user-b".into(),
            },
            Out::AcceptFriend(v5::AcceptFriend {
                from_user_id: "user-b".into(),
            }),
        ),
        (
            NetCommand::FriendDecline {
                user_id: "user-b".into(),
            },
            Out::DeclineFriend(v5::DeclineFriend {
                from_user_id: "user-b".into(),
            }),
        ),
        (
            NetCommand::FriendRemove {
                user_id: "user-b".into(),
            },
            Out::RemoveFriend(v5::RemoveFriend {
                user_id: "user-b".into(),
            }),
        ),
        (
            NetCommand::FriendList,
            Out::ListFriends(v5::ListFriends {}),
        ),
        (
            NetCommand::BlockUser {
                user_id: "user-b".into(),
            },
            Out::BlockUser(v5::BlockUser {
                user_id: "user-b".into(),
            }),
        ),
        (
            NetCommand::UnblockUser {
                user_id: "user-b".into(),
            },
            Out::UnblockUser(v5::UnblockUser {
                user_id: "user-b".into(),
            }),
        ),
        (
            NetCommand::BlockList,
            Out::ListBlocks(v5::ListBlocks {}),
        ),
    ];
    for (index, (cmd, expected)) in cases.into_iter().enumerate() {
        let frame = h.send(&cmd).await;
        assert_eq!(frame.request_id, index as u64 + 1);
        assert_eq!(frame.body, Some(expected), "command {index} mismatch");
        assert!(!matches!(frame.body, Some(Out::Legacy(_))));
    }
}
