// Synthetic native-client → combined gateway/voice daemon → peer media fixture.
use super::{
    AudioFrame, CaptureFeed, VideoFrame,
    peer::broadcast::BroadcastManager,
    peer::{AudioTrack, Tracks},
};
use crate::crypto::identity;
use crate::net;
use crate::net::NetHandle;
use crate::net::trust::TrustStore;
use crate::proto::types::NetCommand;
use crate::proto::types::NetEvent;
use crate::util::encoding::hex;
use ed25519_dalek::{Signer, SigningKey};
use std::{
    path::PathBuf,
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};
struct Gateway {
    child: Child,
    directory: PathBuf,
}
impl Drop for Gateway {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = std::fs::remove_dir_all(&self.directory);
    }
}
const ISSUER: &str = "8a1495ae-7174-4d22-94a5-080f61aa1691";

fn admitted_peer(
    nickname: &str,
    issuer: &SigningKey,
    address: &str,
    fingerprint: &str,
) -> anyhow::Result<NetHandle> {
    let identity = identity::generate(nickname);
    let account_id = uuid::Uuid::new_v4().to_string();
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)?
        .as_secs();
    let claims = serde_json::to_vec(&serde_json::json!({
        "version": 1, "issuer": ISSUER, "subject": account_id,
        "public_key": identity.pubkey_hex, "issued_at": now, "expires_at": now + 600,
        "audience": "vnox-gateway", "display_name": nickname,
        "avatar_url": format!("/v1/avatars/default-v2/{account_id}")
    }))?;
    let mut transcript = b"VNOX-CENTRAL-ACCOUNT-v1\0".to_vec();
    transcript.extend_from_slice(&claims);
    let proof = serde_json::to_vec(&serde_json::json!({
        "claims": hex::encode(&claims),
        "signature": hex::encode(&issuer.sign(&transcript).to_bytes())
    }))?;
    let trust = TrustStore::in_memory();
    trust.pin(&net::trust::parse_address(address)?.key, fingerprint)?;
    Ok(net::spawn_with_admission(identity, trust, proof))
}
async fn wait(handle: &NetHandle, test: impl Fn(&NetEvent) -> bool) -> anyhow::Result<NetEvent> {
    tokio::time::timeout(Duration::from_secs(8), async {
        loop {
            if let Some(event) = handle.try_recv() {
                if let NetEvent::Disconnected { reason, .. } = &event {
                    anyhow::bail!("fixture disconnected: {reason}");
                }
                if let NetEvent::Error { message, .. } = &event {
                    anyhow::bail!("gateway rejected fixture: {message}");
                }
                if test(&event) {
                    return Ok(event);
                }
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .map_err(|_| anyhow::anyhow!("authenticated gateway fixture timed out"))?
}
async fn connect(handle: &NetHandle, address: &str) -> anyhow::Result<String> {
    handle
        .send(NetCommand::Connect {
            address: address.into(),
            auto_reconnect: false,
        })
        .await;
    let session_id = match wait(handle, |event| matches!(event, NetEvent::Connected { .. })).await?
    {
        NetEvent::Connected { session_id, .. } => session_id,
        _ => anyhow::bail!("expected connected event"),
    };
    handle
        .send(NetCommand::JoinChannel {
            channel_id: "voice".into(),
        })
        .await;
    wait(
        handle,
        |event| matches!(event, NetEvent::ChannelState { kind, .. } if kind=="voice"),
    )
    .await?;
    // Browsing text must preserve the independently authorized voice membership.
    handle
        .send(NetCommand::JoinChannel {
            channel_id: "general".into(),
        })
        .await;
    tokio::time::sleep(Duration::from_millis(20)).await;
    Ok(session_id)
}
async fn pump(handle: &NetHandle, manager: &mut BroadcastManager) -> anyhow::Result<()> {
    while let Some(event) = handle.try_recv() {
        match event {
            NetEvent::MediaEvent(event) => manager.on_event(event).map_err(anyhow::Error::msg)?,
            NetEvent::Error { message, .. } => {
                anyhow::bail!("gateway rejected media fixture: {message}");
            }
            NetEvent::Disconnected { reason, .. } => {
                anyhow::bail!("gateway fixture disconnected: {reason}");
            }
            _ => {}
        }
    }
    manager.tick();
    if let Some(error) = manager.take_error() {
        anyhow::bail!("media fixture failed: {error}");
    }
    while let Some(control) = manager.take_control() {
        handle.send(NetCommand::MediaControl(control)).await;
    }
    Ok(())
}
#[tokio::test]
#[ignore = "requires current combined VNOX_SERVERD_BIN (vnox-serverd); synthetic media only"]
async fn gateway_authorizes_real_two_peer_video_and_application_audio() -> anyhow::Result<()> {
    let binary = std::env::var_os("VNOX_SERVERD_BIN").ok_or_else(|| {
        anyhow::anyhow!(
            "set VNOX_SERVERD_BIN to the current combined gateway/voice daemon (vnox-serverd)"
        )
    })?;
    let directory =
        std::env::temp_dir().join(format!("vnox-media-gateway-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&directory)?;
    let port = std::net::TcpListener::bind("127.0.0.1:0")?
        .local_addr()?
        .port();
    let voice_port = std::net::UdpSocket::bind("127.0.0.1:0")?
        .local_addr()?
        .port();
    // Only this disposable gateway trusts this locally generated Central issuer.
    let issuer = SigningKey::generate(&mut rand::rng());
    let issuer_key = hex::encode(&issuer.verifying_key().to_bytes());
    let config = format!(
        r#"
[node]
name="media-fixture"
address="127.0.0.1"
[gateway]
bind="127.0.0.1:{port}"
admin_bind="127.0.0.1:0"
message_rate_per_sec=0
[gateway.central_account]
issuer="{ISSUER}"
public_key="{issuer_key}"
[voice]
bind="127.0.0.1:{voice_port}"
[storage]
data_dir="{}"
backend="sqlite"
sqlite_path="{}/fixture.db"
[server]
mode="private"
"#,
        directory.display(),
        directory.display()
    );
    let config_path = directory.join("config.toml");
    std::fs::write(&config_path, config)?;
    let child = Command::new(binary)
        .arg("--config")
        .arg(config_path)
        .stdout(Stdio::null())
        .stderr(Stdio::inherit())
        .spawn()?;
    let mut gateway = Gateway { child, directory };
    let address = format!("127.0.0.1:{port}");
    tokio::time::timeout(Duration::from_secs(8), async {
        loop {
            anyhow::ensure!(
                gateway.child.try_wait()?.is_none(),
                "gateway exited before ready"
            );
            if tokio::net::TcpStream::connect(&address).await.is_ok() {
                return Ok::<_, anyhow::Error>(());
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await??;
    let published = std::fs::read_to_string(gateway.directory.join("tls").join("fingerprint.txt"))?;
    let publisher_net = admitted_peer("Synthetic publisher", &issuer, &address, published.trim())?;
    let viewer_net = admitted_peer("Synthetic viewer", &issuer, &address, published.trim())?;
    let publisher_session = connect(&publisher_net, &address).await?;
    let viewer_session = connect(&viewer_net, &address).await?;
    let mut publisher = BroadcastManager::default();
    publisher.set_scope(&publisher_session, Some("voice"));
    let mut viewer = BroadcastManager::default();
    viewer.set_scope(&viewer_session, Some("voice"));
    let feed = CaptureFeed::default();
    let share = publisher
        .publish(
            &feed,
            Tracks {
                application_audio: true,
                microphone: false,
            },
        )
        .map_err(anyhow::Error::msg)?;
    let start = Instant::now();
    let mut samples = 0usize;
    let mut requested = false;
    let mut received_pcm = Vec::new();
    let mut received_video = false;
    while start.elapsed() < Duration::from_secs(15) {
        feed.fixture_video(VideoFrame {
            width: 64,
            height: 48,
            rgba: [200, 50, 70, 255].repeat(64 * 48),
            timestamp_ns: None,
        });
        let pcm = (samples..samples + 960)
            .flat_map(|n| {
                let sample = (n as f32 * 440.0 * std::f32::consts::TAU / 48_000.0).sin() * 0.3;
                [sample, sample]
            })
            .collect();
        samples += 960;
        feed.fixture_audio(AudioFrame {
            samples: pcm,
            rate: 48_000,
            channels: 2,
        });
        pump(&publisher_net, &mut publisher).await?;
        pump(&viewer_net, &mut viewer).await?;
        if !requested && viewer.shares().iter().any(|item| item.id == share) {
            viewer.watch(&share).map_err(anyhow::Error::msg)?;
            requested = true;
        }
        if let Some(remote) = viewer.remote_feed(&share) {
            if let Some(frame) = remote.take_video() {
                assert_eq!((frame.width, frame.height), (64, 48));
                received_video = true;
            }
            while let Some(pcm) = remote.take_audio(AudioTrack::Application) {
                received_pcm.extend(pcm.samples.into_iter().step_by(2));
            }
            assert_eq!(
                remote
                    .microphone_samples
                    .load(std::sync::atomic::Ordering::Relaxed),
                0,
                "unrequested microphone not delivered"
            );
        }
        if received_video && received_pcm.len() > 24_000 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert!(
        publisher.publishing() && publisher.viewer_count() == 1,
        "gateway authorized connected viewer"
    );
    assert!(
        received_video && received_pcm.len() > 24_000,
        "actual decoded video and Opus reached consenting viewer"
    );
    let frequency = received_pcm
        .windows(2)
        .filter(|p| p[0] < 0.0 && p[1] >= 0.0)
        .count() as f32
        * 48_000.0
        / received_pcm.len() as f32;
    assert!(
        (frequency - 440.0).abs() < 60.0,
        "actual selected fixture audio: {frequency} Hz"
    );
    publisher.stop_publishing();
    pump(&publisher_net, &mut publisher).await?;
    let stop = Instant::now();
    while viewer.is_watching(&share) && stop.elapsed() < Duration::from_secs(3) {
        pump(&viewer_net, &mut viewer).await?;
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert!(
        !viewer.is_watching(&share),
        "authenticated STOP revoked receiver transport"
    );
    Ok(())
}
