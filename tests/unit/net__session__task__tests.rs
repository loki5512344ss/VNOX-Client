use super::{NetCommand, SessionTarget, forget_rejoin_channel, mpsc, should_retry, wait_for_connect};

#[test]
fn leave_during_reconnect_backoff_prevents_voice_room_autorejoin() {
    let mut target = SessionTarget {
        address: "node.example:7600".into(),
        auto_reconnect: true,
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
    assert_eq!(
        wait_for_connect(&mut receiver).await.unwrap().address,
        "127.0.0.1:7600"
    );
}
