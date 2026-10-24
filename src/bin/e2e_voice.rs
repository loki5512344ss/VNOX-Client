//! Headless authenticated voice smoke test. Run vnox-serverd first (combined gateway+voice relay).
use anyhow::{Context, Result};
use tokio::time::{Duration, timeout};
use vnox_client::{
    identity,
    net::{self, NetCommand, NetEvent, NetHandle, voice},
};
async fn event(handle: &NetHandle, predicate: impl Fn(&NetEvent) -> bool) -> Result<NetEvent> {
    timeout(Duration::from_secs(8), async {
        loop {
            if let Some(event) = handle.try_recv() {
                if let NetEvent::Disconnected { ref reason, .. } = event {
                    anyhow::bail!("connection ended: {reason}");
                }
                if let NetEvent::Error { code, ref message } = event {
                    anyhow::bail!("gateway error {code}: {message}");
                }
                if predicate(&event) {
                    return Ok(event);
                }
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .context("timed out waiting for network event")?
}
async fn client(name: &str, address: &str) -> Result<NetHandle> {
    let handle = net::spawn(identity::generate(name));
    handle
        .send(NetCommand::Connect {
            address: address.into(),
            auto_reconnect: false,
        })
        .await;
    event(
        &handle,
        |event| matches!(event,NetEvent::ChannelState {channel_id,..} if channel_id=="general"),
    )
    .await?;
    handle
        .send(NetCommand::JoinChannel {
            channel_id: "voice".into(),
        })
        .await;
    event(
        &handle,
        |event| matches!(event,NetEvent::ChannelState {channel_id,..} if channel_id=="voice"),
    )
    .await?;
    Ok(handle)
}
#[tokio::main]
async fn main() -> Result<()> {
    let address = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "127.0.0.1:7600".into());
    let alice = client("voice-fixture-alice", &address).await?;
    let bob = client("voice-fixture-bob", &address).await?;
    // The real network layer registers the current credentials with encrypted empty-Opus packets.
    tokio::time::sleep(Duration::from_millis(250)).await;
    let marker = b"authenticated-vnox-voice-fixture";
    alice
        .send(NetCommand::SendVoice {
            channel_id: voice::channel_key("voice"),
            voice_seq: 1,
            timestamp: 48000,
            opus_data: marker.to_vec(),
        })
        .await;
    event(&bob,|event|matches!(event,NetEvent::VoicePacket {opus_data,sender_id,..} if opus_data==marker && !sender_id.is_empty())).await?;
    alice
        .send(NetCommand::JoinChannel {
            channel_id: "general".into(),
        })
        .await;
    alice
        .send(NetCommand::LeaveChannel {
            channel_id: "general".into(),
        })
        .await;
    // A control response synchronizes both commands before testing the retained voice route.
    alice.send(NetCommand::ChannelList).await;
    event(&alice, |event| {
        matches!(event, NetEvent::ChannelListEvent { .. })
    })
    .await?;
    let second = b"voice-retained-after-text-navigation";
    bob.send(NetCommand::SendVoice {
        channel_id: voice::channel_key("voice"),
        voice_seq: 2,
        timestamp: 96000,
        opus_data: second.to_vec(),
    })
    .await;
    event(
        &alice,
        |event| matches!(event,NetEvent::VoicePacket {opus_data,..} if opus_data==second),
    )
    .await?;
    alice
        .send(NetCommand::SendVoice {
            channel_id: voice::channel_key("voice"),
            voice_seq: 3,
            timestamp: 144000,
            opus_data: second.to_vec(),
        })
        .await;
    event(
        &bob,
        |event| matches!(event,NetEvent::VoicePacket {opus_data,..} if opus_data==second),
    )
    .await?;
    alice.send(NetCommand::Disconnect).await;
    bob.send(NetCommand::Disconnect).await;
    println!("Authenticated v2 UDP voice relay passed");
    Ok(())
}
