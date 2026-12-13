use super::{
    NetCommand, SessionTarget, forget_rejoin_channel, mpsc, should_retry, wait_for_connect,
};

#[test]
fn leave_during_reconnect_backoff_prevents_voice_room_autorejoin() {
    let mut target = SessionTarget {
        address: "node.example:7600".into(),
        auto_reconnect: true,
        admission_proof: None,
        channels: vec!["general".into(), "voice-room".into(), "pending-room".into()],
    };
    for channel in ["voice-room", "pending-room"] {
        forget_rejoin_channel(&mut target, channel);
    }
    assert_eq!(target.channels, vec!["general"]);
    assert!(target.auto_reconnect);
    assert_eq!(target.address, "node.example:7600");
}

#[test]
fn expired_account_stops_retry_but_outage_keeps_retry_policy() {
    let account =
        anyhow::Error::new(crate::net::account::SignInRequired).context("gateway handshake failed");
    assert!(!should_retry(&account, true));
    let outage = anyhow::anyhow!("Central temporarily unavailable");
    assert!(should_retry(&outage, true));
    assert!(!should_retry(&outage, false));
}

#[tokio::test]
async fn disconnected_cancel_does_not_disable_later_connections() {
    let (sender, mut receiver) = mpsc::channel(4);
    sender.send(NetCommand::Disconnect).await.unwrap();
    sender
        .send(NetCommand::Connect {
            address: "127.0.0.1:7600".into(),
            auto_reconnect: false,
        })
        .await
        .unwrap();
    let identity = crate::crypto::identity::generate("wait");
    let options = crate::net::SessionOptions {
        trust: crate::net::trust::TrustStore::in_memory(),
        admission_proof: None,
        olm_state_dir: None,
        #[cfg(debug_assertions)]
        olm_test_observer: None,
    };
    let (event_tx, _event_rx) = mpsc::channel(4);
    assert_eq!(
        wait_for_connect(&identity, &options, &event_tx, &mut receiver)
            .await
            .unwrap()
            .address,
        "127.0.0.1:7600"
    );
}

#[tokio::test]
async fn invalid_explicit_admission_requires_sign_in_without_connecting_or_retrying() {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let identity = crate::crypto::identity::generate("explicit-proof");
    let handle = crate::net::spawn_with_admission(
        identity,
        crate::net::trust::TrustStore::in_memory(),
        b"invalid-proof".to_vec(),
    );
    handle
        .send(NetCommand::Connect {
            address: listener.local_addr().unwrap().to_string(),
            auto_reconnect: true,
        })
        .await;
    tokio::time::timeout(std::time::Duration::from_secs(2), async {
        let mut sign_in = false;
        loop {
            if let Some(event) = handle.try_recv() {
                match event {
                    crate::proto::types::NetEvent::AccountRequired => sign_in = true,
                    crate::proto::types::NetEvent::Disconnected { will_retry, .. } => {
                        assert!(sign_in);
                        assert!(!will_retry);
                        break;
                    }
                    other => panic!("unexpected admission event: {other:?}"),
                }
            }
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    assert!(
        tokio::time::timeout(std::time::Duration::from_millis(30), listener.accept())
            .await
            .is_err()
    );
}
