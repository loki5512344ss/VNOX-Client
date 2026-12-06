//! Headless authenticated voice smoke test. Run vnox-serverd first (combined gateway+voice relay).
//!
//! The control connection is TLS 1.3, so the gateway certificate must be trusted. Pass the
//! fingerprint printed by the gateway (`--fingerprint HEX`) or, for a throwaway loopback
//! check only, `--trust-first-use`. The trust store is in memory: nothing is persisted.
use anyhow::{Context, Result};
use tokio::time::{Duration, timeout};
use vnox_client::crypto::identity;
use vnox_client::net;
use vnox_client::net::NetHandle;
use vnox_client::net::features::voice;
use vnox_client::proto::types::NetCommand;
use vnox_client::proto::types::NetEvent;
async fn event(handle: &NetHandle, predicate: impl Fn(&NetEvent) -> bool) -> Result<NetEvent> {
    timeout(Duration::from_secs(8), async {
        loop {
            if let Some(event) = handle.try_recv() {
                if predicate(&event) {
                    return Ok(event);
                }
                if let NetEvent::Disconnected { ref reason, .. } = event {
                    anyhow::bail!("connection ended: {reason}");
                }
                if let NetEvent::Error { code, ref message } = event {
                    anyhow::bail!("gateway error {code}: {message}");
                }
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .context("timed out waiting for network event")?
}
/// How the smoke test decides about the gateway certificate.
enum Trust {
    Fingerprint(String),
    FirstUse,
}

async fn client(name: &str, address: &str, trust: &Trust) -> Result<NetHandle> {
    let handle = net::spawn_with_trust(
        identity::generate(name),
        net::trust::TrustStore::in_memory(),
    );
    let key = net::trust::parse_address(address)?.key;
    match trust {
        Trust::Fingerprint(fingerprint) => handle.trust().pin(&key, fingerprint)?,
        Trust::FirstUse => {}
    }
    handle
        .send(NetCommand::Connect {
            address: address.into(),
            auto_reconnect: false,
        })
        .await;
    if matches!(trust, Trust::FirstUse) {
        // The explicit opt-in replaces the interactive prompt: pin what the gateway presents.
        if let NetEvent::TrustProblem(net::trust::TrustProblem::Untrusted { fingerprint, .. }) =
            event(&handle, |e| matches!(e, NetEvent::TrustProblem(_))).await?
        {
            eprintln!("trusting gateway fingerprint {fingerprint} (--trust-first-use)");
            handle.trust().pin(&key, &fingerprint)?;
            // The refused first attempt reports its disconnect before we reconnect.
            event(&handle, |e| matches!(e, NetEvent::Disconnected { .. })).await?;
            handle
                .send(NetCommand::Connect {
                    address: address.into(),
                    auto_reconnect: false,
                })
                .await;
        }
    }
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
    let mut address = "127.0.0.1:7600".to_string();
    let mut trust = None;
    let mut args = std::env::args().skip(1);
    while let Some(argument) = args.next() {
        match argument.as_str() {
            "--trust-first-use" => trust = Some(Trust::FirstUse),
            "--fingerprint" => {
                let value = args.next().context("--fingerprint needs a value")?;
                trust = Some(Trust::Fingerprint(net::trust::normalize_fingerprint(
                    &value,
                )?));
            }
            other => address = other.to_string(),
        }
    }
    let trust = trust.context(
        "the gateway certificate must be trusted: pass --fingerprint HEX (from the gateway log) or --trust-first-use",
    )?;
    let alice = client("voice-fixture-alice", &address, &trust).await?;
    let bob = client("voice-fixture-bob", &address, &trust).await?;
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
    println!("TLS 1.3 control plane and authenticated UDP voice relay passed");
    Ok(())
}
