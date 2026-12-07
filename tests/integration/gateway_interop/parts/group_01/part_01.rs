// Real gateway fixture over TLS 1.3 (LNEx v4) with locally signed Central admission.
// Run with VNOX_GATEWAY_BIN=/path/to/vnox-gateway cargo test --test gateway_interop -- --ignored.
use ed25519_dalek::{Signer, SigningKey};
use std::{
    path::PathBuf,
    process::{Child, Command, Stdio},
    time::Duration,
};
use vnox_client::crypto::identity;
use vnox_client::net;
use vnox_client::net::NetHandle;
use vnox_client::net::trust::TrustProblem;
use vnox_client::net::trust::TrustStore;
use vnox_client::proto::types::NetCommand;
use vnox_client::proto::types::NetEvent;
use vnox_client::util::encoding::hex;

const ISSUER: &str = "8a1495ae-7174-4d22-94a5-080f61aa1691";

fn admitted_peer(nickname: &str, issuer: &SigningKey) -> (NetHandle, String) {
    let identity = identity::generate(nickname);
    let user_id = identity.pubkey_hex.clone();
    let account_id = uuid::Uuid::new_v4().to_string();
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    let claims = serde_json::to_vec(&serde_json::json!({
        "version": 1, "issuer": ISSUER, "subject": account_id,
        "public_key": identity.pubkey_hex, "issued_at": now, "expires_at": now + 600,
        "audience": "vnox-gateway", "display_name": nickname,
        "avatar_url": format!("/v1/avatars/default-v2/{account_id}")
    }))
    .unwrap();
    let mut transcript = b"VNOX-CENTRAL-ACCOUNT-v1\0".to_vec();
    transcript.extend_from_slice(&claims);
    let proof = serde_json::to_vec(&serde_json::json!({
        "claims": hex::encode(&claims),
        "signature": hex::encode(&issuer.sign(&transcript).to_bytes())
    }))
    .unwrap();
    (
        net::spawn_with_admission(identity, TrustStore::in_memory(), proof),
        user_id,
    )
}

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
async fn event(handle: &NetHandle, predicate: impl Fn(&NetEvent) -> bool) -> NetEvent {
    static STAGE: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let stage = STAGE.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
    eprintln!("waiting for gateway fixture stage {stage}");
    tokio::time::timeout(Duration::from_secs(8), async {
        loop {
            if let Some(event) = handle.try_recv() {
                if predicate(&event) {
                    return event;
                }
                if let NetEvent::Disconnected { ref reason, .. } = event {
                    panic!("unexpected disconnect: {reason}");
                }
                if let NetEvent::Error { code, ref message } = event {
                    panic!("gateway error {code}: {message}");
                }
                if let NetEvent::WebhookError(ref result) = event {
                    panic!(
                        "unexpected webhook error at stage {stage}, request {}: {} ({})",
                        result.request_id, result.message, result.code
                    );
                }
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .unwrap_or_else(|_| panic!("gateway event timeout at stage {stage}"))
}
/// First connection: the client must stop at the untrusted certificate, show the same
/// fingerprint the gateway published, and connect only after the fingerprint is pinned.
async fn connect_with_first_trust(handle: &NetHandle, address: &str, published: &str) {
    handle
        .send(NetCommand::Connect {
            address: address.into(),
            auto_reconnect: false,
        })
        .await;
    let prompt = event(handle, |e| matches!(e, NetEvent::TrustProblem(_))).await;
    let NetEvent::TrustProblem(TrustProblem::Untrusted { fingerprint, .. }) = prompt else {
        panic!("expected the first-use trust prompt, got {prompt:?}");
    };
    assert_eq!(
        fingerprint, published,
        "the prompt must show the fingerprint published by the gateway"
    );
    event(handle, |e| {
        matches!(
            e,
            NetEvent::Disconnected {
                will_retry: false,
                ..
            }
        )
    })
    .await;
    let key = net::trust::parse_address(address).unwrap().key;
    handle.trust().pin(&key, &fingerprint).unwrap();
    handle
        .send(NetCommand::Connect {
            address: address.into(),
            auto_reconnect: false,
        })
        .await;
}

fn free_port() -> u16 {
    std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port()
}
