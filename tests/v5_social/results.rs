use vnox_client::proto::types::{NetCommand, NetEvent};
use vnox_client::proto::v5::{self, PresenceStatus, server_frame};

#[tokio::test]
async fn dm_results_map_to_existing_events() {
    let mut h = crate::support::Harness::new();
    let frame = h
        .send(&NetCommand::DmStart {
            target_user_id: "bob".into(),
        })
        .await;
    let event = h
        .respond(
            frame.request_id,
            server_frame::Body::StartDmResult(v5::StartDmResult {
                dm_id: "dm-1".into(),
                other_user_id: "bob".into(),
                other_nickname: "Bob".into(),
                messages: vec![v5::DmMessage {
                    dm_id: "dm-1".into(),
                    sender_id: "bob".into(),
                    content: "hi".into(),
                    timestamp: 12,
                }],
                unread_count: 3,
                other_account_id: "acct-b".into(),
            }),
        )
        .await
        .unwrap();
    match event {
        NetEvent::DmStart {
            dm_id,
            other_user_id,
            other_account_id,
            other_nickname,
            messages,
            unread_count,
        } => {
            assert_eq!(dm_id, "dm-1");
            assert_eq!(other_user_id, "bob");
            assert_eq!(other_account_id, "acct-b");
            assert_eq!(other_nickname, "Bob");
            assert_eq!(unread_count, 3);
            assert_eq!(messages.len(), 1);
            assert_eq!(messages[0].message_id, "");
            assert_eq!(messages[0].sender_id, "bob");
            assert_eq!(messages[0].content, "hi");
            assert_eq!(messages[0].timestamp, 12);
            assert_eq!(messages[0].reply_to, None);
        }
        other => panic!("unexpected {other:?}"),
    }

    let frame = h
        .send(&NetCommand::DmSend {
            dm_id: "dm-1".into(),
            content: "hello".into(),
        })
        .await;
    let event = h
        .respond(
            frame.request_id,
            server_frame::Body::SendDmResult(v5::SendDmResult {
                dm_id: "dm-1".into(),
                sender_id: "alice".into(),
                content: "hello".into(),
                timestamp: 99,
            }),
        )
        .await
        .unwrap();
    assert!(matches!(
        event,
        NetEvent::DmMessage { dm_id, sender_id, content, timestamp }
            if dm_id == "dm-1" && sender_id == "alice" && content == "hello" && timestamp == 99
    ));

    let frame = h
        .send(&NetCommand::DmSearch {
            dm_id: "dm-1".into(),
            query: "h".into(),
        })
        .await;
    let event = h
        .respond(
            frame.request_id,
            server_frame::Body::GetDmHistoryResult(v5::GetDmHistoryResult {
                dm_id: "dm-1".into(),
                messages: vec![v5::DmMessage {
                    dm_id: "dm-1".into(),
                    sender_id: "bob".into(),
                    content: "hi".into(),
                    timestamp: 12,
                }],
            }),
        )
        .await
        .unwrap();
    assert!(matches!(
        event,
        NetEvent::DmHistory { dm_id, messages }
            if dm_id == "dm-1" && messages.len() == 1 && messages[0].content == "hi"
    ));

    let frame = h
        .send(&NetCommand::DmReadAck {
            dm_id: "dm-1".into(),
        })
        .await;
    assert!(
        h.respond(
            frame.request_id,
            server_frame::Body::AckDmReadResult(v5::AckDmReadResult {})
        )
        .await
        .is_none()
    );
}

#[tokio::test]
async fn e2ee_results_keep_existing_notifications_and_history() {
    let mut h = crate::support::Harness::new();
    let frame = h
        .send(&NetCommand::E2eeDmKeyExchange {
            dm_id: "dm-1".into(),
            e2ee_public_key: vec![1; 32],
        })
        .await;
    let event = h
        .respond(
            frame.request_id,
            server_frame::Body::ExchangeE2eeDmKeyResult(v5::ExchangeE2eeDmKeyResult {
                dm_id: "dm-1".into(),
            }),
        )
        .await
        .unwrap();
    assert!(matches!(
        event,
        NetEvent::E2eeDmKeyExchangeAck { dm_id } if dm_id == "dm-1"
    ));

    let frame = h
        .send(&NetCommand::E2eeDmSend {
            dm_id: "dm-1".into(),
            ciphertext: vec![5; 8],
        })
        .await;
    let event = h
        .respond(
            frame.request_id,
            server_frame::Body::SendE2eeDmResult(v5::SendE2eeDmResult {
                dm_id: "dm-1".into(),
                sender_id: "alice".into(),
                ciphertext: vec![5; 8],
                timestamp: 55,
            }),
        )
        .await
        .unwrap();
    assert!(matches!(
        event,
        NetEvent::E2eeDmMessage { dm_id, sender_id, ciphertext, timestamp }
            if dm_id == "dm-1" && sender_id == "alice" && ciphertext == vec![5; 8] && timestamp == 55
    ));

    let frame = h
        .send(&NetCommand::E2eeDmHistory {
            dm_id: "dm-1".into(),
            limit: None,
        })
        .await;
    let message = v5::E2eeDmMessage {
        dm_id: "dm-1".into(),
        sender_id: "bob".into(),
        ciphertext: vec![6; 4],
        timestamp: 77,
    };
    let event = h
        .respond(
            frame.request_id,
            server_frame::Body::GetE2eeDmHistoryResult(v5::GetE2eeDmHistoryResult {
                dm_id: "dm-1".into(),
                messages: vec![message.clone()],
            }),
        )
        .await
        .unwrap();
    assert!(matches!(
        event,
        NetEvent::E2eeDmHistory { dm_id, messages } if dm_id == "dm-1" && messages == vec![message]
    ));
}

#[tokio::test]
async fn friend_block_and_presence_results_correlate_by_request_id() {
    let mut h = crate::support::Harness::new();
    let frame = h.send(&NetCommand::FriendList).await;
    assert!(
        h.respond(
            frame.request_id + 100,
            server_frame::Body::ListFriendsResult(v5::ListFriendsResult { friends: vec![] })
        )
        .await
        .is_none()
    );
    let event = h
        .respond(
            frame.request_id,
            server_frame::Body::ListFriendsResult(v5::ListFriendsResult {
                friends: vec![
                    v5::FriendInfo {
                        user_id: "bob".into(),
                        nickname: "Bob".into(),
                        status: PresenceStatus::Idle as i32,
                        since: 1,
                    },
                    v5::FriendInfo {
                        user_id: "carol".into(),
                        nickname: "Carol".into(),
                        status: 999,
                        since: 2,
                    },
                ],
            }),
        )
        .await
        .unwrap();
    match event {
        NetEvent::FriendList { friends } => {
            assert_eq!(friends.len(), 2);
            assert_eq!(friends[0].status, "IDLE");
            assert_eq!(friends[1].status, "OFFLINE");
        }
        other => panic!("unexpected {other:?}"),
    }

    let frame = h
        .send(&NetCommand::BlockUser {
            user_id: "bob".into(),
        })
        .await;
    let event = h
        .respond(
            frame.request_id,
            server_frame::Body::BlockUserResult(v5::BlockUserResult {}),
        )
        .await
        .unwrap();
    assert!(matches!(event, NetEvent::BlockedUser { user_id } if user_id == "bob"));

    let frame = h
        .send(&NetCommand::UnblockUser {
            user_id: "bob".into(),
        })
        .await;
    let event = h
        .respond(
            frame.request_id,
            server_frame::Body::UnblockUserResult(v5::UnblockUserResult {}),
        )
        .await
        .unwrap();
    assert!(matches!(event, NetEvent::UnblockedUser { user_id } if user_id == "bob"));

    let frame = h.send(&NetCommand::BlockList).await;
    let event = h
        .respond(
            frame.request_id,
            server_frame::Body::ListBlocksResult(v5::ListBlocksResult {
                blocked: vec!["bob".into()],
            }),
        )
        .await
        .unwrap();
    assert!(matches!(event, NetEvent::BlockList { blocked } if blocked == vec!["bob"]));

    let frame = h
        .send(&NetCommand::PresenceUpdate {
            status: "online".into(),
            custom_status: None,
            activity: None,
            activity_text: None,
        })
        .await;
    assert!(
        h.respond(
            frame.request_id,
            server_frame::Body::UpdatePresenceResult(v5::UpdatePresenceResult {})
        )
        .await
        .is_none()
    );

}
