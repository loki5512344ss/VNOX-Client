use vnox_client::proto::types::{NetCommand, NetEvent};
use vnox_client::proto::v5::{
    self, ErrorCode, FriendEventType, PresenceActivityType, PresenceStatus, server_frame,
};

#[tokio::test]
async fn social_pushes_use_zero_request_id_and_map_to_existing_events() {
    let mut h = crate::support::Harness::new();
    let event = h
        .respond(
            0,
            server_frame::Body::DmMessageEvent(v5::DmMessageEvent {
                dm_id: "dm-1".into(),
                sender_id: "bob".into(),
                content: "hi".into(),
                timestamp: 4,
            }),
        )
        .await
        .unwrap();
    assert!(matches!(
        event,
        NetEvent::DmMessage { dm_id, sender_id, content, timestamp }
            if dm_id == "dm-1" && sender_id == "bob" && content == "hi" && timestamp == 4
    ));

    let event = h
        .respond(
            0,
            server_frame::Body::E2eeDmKeyExchangeEvent(v5::E2eeDmKeyExchangeEvent {
                dm_id: "dm-1".into(),
                e2ee_public_key: vec![7; 32],
            }),
        )
        .await
        .unwrap();
    assert!(matches!(
        event,
        NetEvent::E2eeDmKeyExchange { dm_id, e2ee_public_key }
            if dm_id == "dm-1" && e2ee_public_key == vec![7; 32]
    ));

    let event = h
        .respond(
            0,
            server_frame::Body::E2eeDmKeyExchangeAckEvent(v5::E2eeDmKeyExchangeAckEvent {
                dm_id: "dm-1".into(),
            }),
        )
        .await
        .unwrap();
    assert!(matches!(event, NetEvent::E2eeDmKeyExchangeAck { dm_id } if dm_id == "dm-1"));

    let event = h
        .respond(
            0,
            server_frame::Body::E2eeDmMessageEvent(v5::E2eeDmMessageEvent {
                dm_id: "dm-1".into(),
                sender_id: "bob".into(),
                ciphertext: vec![9; 8],
                timestamp: 8,
            }),
        )
        .await
        .unwrap();
    assert!(matches!(
        event,
        NetEvent::E2eeDmMessage { dm_id, sender_id, ciphertext, timestamp }
            if dm_id == "dm-1" && sender_id == "bob" && ciphertext == vec![9; 8] && timestamp == 8
    ));

    let event = h
        .respond(
            0,
            server_frame::Body::FriendEvent(v5::FriendEvent {
                event: FriendEventType::RequestReceived as i32,
                user_id: "bob".into(),
                nickname: Some("Bob".into()),
            }),
        )
        .await
        .unwrap();
    assert!(
        matches!(event, NetEvent::FriendRequested { user_id, nickname } if user_id == "bob" && nickname == "Bob")
    );

    let event = h
        .respond(
            0,
            server_frame::Body::FriendEvent(v5::FriendEvent {
                event: FriendEventType::RequestAccepted as i32,
                user_id: "carol".into(),
                nickname: Some("Carol".into()),
            }),
        )
        .await
        .unwrap();
    assert!(
        matches!(event, NetEvent::FriendAccepted { user_id, nickname } if user_id == "carol" && nickname == "Carol")
    );

    let event = h
        .respond(
            0,
            server_frame::Body::FriendEvent(v5::FriendEvent {
                event: FriendEventType::FriendRemoved as i32,
                user_id: "dave".into(),
                nickname: None,
            }),
        )
        .await
        .unwrap();
    assert!(matches!(event, NetEvent::FriendRemoved { user_id } if user_id == "dave"));

    let event = h
        .respond(
            0,
            server_frame::Body::PresenceEvent(v5::PresenceEvent {
                user_id: "bob".into(),
                nickname: "Bob".into(),
                status: PresenceStatus::DoNotDisturb as i32,
                activity_type: PresenceActivityType::Playing as i32,
                activity_text: None,
            }),
        )
        .await
        .unwrap();
    assert!(matches!(
        event,
        NetEvent::PresenceUpdated { user_id, status, activity, .. }
            if user_id == "bob" && status == "DO_NOT_DISTURB" && activity.as_deref() == Some("PLAYING")
    ));
}

#[tokio::test]
async fn pushes_with_nonzero_request_ids_are_ignored_and_do_not_consume_pending() {
    let mut h = crate::support::Harness::new();
    let frame = h.send(&NetCommand::FriendList).await;
    let wrong_push = h
        .respond(
            frame.request_id,
            server_frame::Body::PresenceEvent(v5::PresenceEvent {
                user_id: "bob".into(),
                nickname: "Bob".into(),
                status: PresenceStatus::Online as i32,
                activity_type: PresenceActivityType::Unspecified as i32,
                activity_text: None,
            }),
        )
        .await;
    assert!(wrong_push.is_none(), "pushes must carry request_id 0");
    let still_pending = h
        .respond(
            frame.request_id,
            server_frame::Body::ListFriendsResult(v5::ListFriendsResult { friends: vec![] }),
        )
        .await
        .unwrap();
    assert!(matches!(still_pending, NetEvent::FriendList { friends } if friends.is_empty()));
}

#[tokio::test]
async fn social_errors_are_top_level_errors_with_v5_codes_and_pending_cleanup() {
    let mut h = crate::support::Harness::new();
    let frame = h
        .send(&NetCommand::DmStart {
            target_user_id: "alice".into(),
        })
        .await;
    let event = h
        .respond_error(frame.request_id, ErrorCode::Forbidden, "blocked")
        .await
        .unwrap();
    assert!(matches!(
        event,
        NetEvent::Error { code, message }
            if code == ErrorCode::Forbidden as u32 && message == "blocked"
    ));
    assert!(
        h.respond(
            frame.request_id,
            server_frame::Body::StartDmResult(v5::StartDmResult::default())
        )
        .await
        .is_none(),
        "error must clear the pending request"
    );

    let frame = h.send(&NetCommand::FriendList).await;
    let event = h
        .respond(
            frame.request_id,
            server_frame::Body::Error(v5::Error {
                code: 9999,
                message: "mystery".into(),
                ..Default::default()
            }),
        )
        .await
        .unwrap();
    assert!(matches!(
        event,
        NetEvent::Error { code, message }
            if code == ErrorCode::Internal as u32 && message == "mystery"
    ));
}
