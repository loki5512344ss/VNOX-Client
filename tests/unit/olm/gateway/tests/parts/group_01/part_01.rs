use ed25519_dalek::{Signer, SigningKey};
use std::{
    io::Write,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{Arc, Mutex},
    time::Duration,
};
use vnox_client::crypto::identity;
use vnox_client::crypto::identity::Identity;
use vnox_client::crypto::store::OlmStore;
use vnox_client::net;
use vnox_client::net::NetHandle;
use vnox_client::net::NetOptions;
use vnox_client::net::trust::TrustStore;
use vnox_client::proto::types::NetCommand;
use vnox_client::proto::types::NetEvent;
use vnox_client::util::encoding::hex;

const ISSUER: &str = "8a1495ae-7174-4d22-94a5-080f61aa1691";
const OFFLINE: &str = "Olm-only distinct offline secret 3cd03b37";

#[derive(Default)]
struct Trace {
    armed: bool,
    request: Option<String>,
    attempts: Vec<crate::proto::devices::ToDeviceRequest>,
    receipts: Vec<crate::proto::devices::ToDeviceSendReply>,
}

fn observer(trace: Arc<Mutex<Trace>>) -> Arc<dyn Fn(net::OlmTestEvent) -> bool + Send + Sync> {
    Arc::new(move |event| {
        let mut trace = trace.lock().unwrap();
        match event {
            net::OlmTestEvent::Outgoing(request)
                if matches!(request.body, Some(crate::proto::devices::to_device_request::Body::Send(_))) =>
            {
                if trace.armed && trace.request.is_none() {
                    trace.request = Some(request.request_id.clone());
                }
                if trace.request.as_deref() == Some(&request.request_id) && trace.attempts.len() < 4
                {
                    trace.attempts.push(request);
                }
                // The transport ignores this value for outgoing observations.
                false
            }
            net::OlmTestEvent::Incoming(result)
                if trace.request.as_deref() == Some(&result.request_id) =>
            {
                if let Some(crate::proto::devices::to_device_result::Outcome::Result(crate::proto::devices::ToDeviceReply {
                    body: Some(crate::proto::devices::to_device_reply::Body::Send(receipt)),
                })) = result.outcome
                {
                    let first = trace.receipts.is_empty();
                    if trace.receipts.len() < 4 {
                        trace.receipts.push(receipt);
                    }
                    return !first;
                }
                true
            }
            _ => true,
        }
    })
}

struct Gateway {
    child: Child,
    directory: tempfile::TempDir,
    address: String,
    fingerprint: String,
    issuer: SigningKey,
}
impl Drop for Gateway {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Gateway {
    async fn start() -> Self {
        let binary =
            std::env::var_os("VNOX_GATEWAY_BIN").expect("set VNOX_GATEWAY_BIN to rebuilt gateway");
        let directory = tempfile::tempdir().unwrap();
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        drop(listener);
        let issuer = SigningKey::generate(&mut rand::rng());
        let public_key = hex::encode(&issuer.verifying_key().to_bytes());
        let config = format!(
            r#"
[node]
name = "olm-fixture"
address = "127.0.0.1"
[gateway]
bind = "127.0.0.1:{port}"
admin_bind = "127.0.0.1:0"
message_rate_per_sec = 0
[gateway.central_account]
issuer = "{ISSUER}"
public_key = "{public_key}"
[voice]
bind = "127.0.0.1:0"
[storage]
data_dir = "{}"
backend = "sqlite"
sqlite_path = "{}/fixture.db"
[server]
mode = "private"
"#,
            directory.path().display(),
            directory.path().display()
        );
        let config_path = directory.path().join("config.toml");
        std::fs::write(&config_path, config).unwrap();
        let mut child = Command::new(binary)
            .arg("--config")
            .arg(config_path)
            .stdout(Stdio::null())
            .stderr(Stdio::inherit())
            .spawn()
            .unwrap();
        let address = format!("127.0.0.1:{port}");
        tokio::time::timeout(Duration::from_secs(10), async {
            loop {
                assert!(
                    child.try_wait().unwrap().is_none(),
                    "gateway exited during startup"
                );
                if tokio::net::TcpStream::connect(&address).await.is_ok() {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        })
        .await
        .unwrap();
        let fingerprint = std::fs::read_to_string(directory.path().join("tls/fingerprint.txt"))
            .unwrap()
            .trim()
            .to_owned();
        Self {
            child,
            directory,
            address,
            fingerprint,
            issuer,
        }
    }
}

struct Peer {
    identity: Identity,
    account: String,
    directory: tempfile::TempDir,
    handle: NetHandle,
    trace: Arc<Mutex<Trace>>,
}
impl Peer {
    fn new(name: &str, gateway: &Gateway) -> Self {
        let identity = identity::generate(name);
        let account = uuid::Uuid::new_v4().to_string();
        let directory = tempfile::tempdir().unwrap();
        let trace = Arc::new(Mutex::new(Trace::default()));
        let handle = Self::spawn(
            &identity,
            &account,
            directory.path(),
            gateway,
            Some(observer(trace.clone())),
        );
        Self {
            identity,
            account,
            directory,
            handle,
            trace,
        }
    }

    fn spawn(
        identity: &Identity,
        account: &str,
        path: &Path,
        gateway: &Gateway,
        observer: Option<Arc<dyn Fn(net::OlmTestEvent) -> bool + Send + Sync>>,
    ) -> NetHandle {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs();
        let claims = serde_json::to_vec(&serde_json::json!({
            "version":1,"issuer":ISSUER,"subject":account,"public_key":identity.pubkey_hex,
            "issued_at":now,"expires_at":now+600,"audience":"vnox-gateway",
            "display_name":identity.nickname,"avatar_url":format!("/v1/avatars/default-v2/{account}")
        }))
        .unwrap();
        let mut transcript = b"VNOX-CENTRAL-ACCOUNT-v1\0".to_vec();
        transcript.extend_from_slice(&claims);
        let proof = serde_json::to_vec(&serde_json::json!({"claims":hex::encode(&claims),"signature":hex::encode(&gateway.issuer.sign(&transcript).to_bytes())})).unwrap();
        let trust = TrustStore::in_memory();
        trust
            .pin(
                &net::trust::parse_address(&gateway.address).unwrap().key,
                &gateway.fingerprint,
            )
            .unwrap();
        net::spawn_with_options(
            identity.clone(),
            NetOptions {
                trust,
                admission_proof: Some(proof),
                olm_state_dir: Some(path.to_owned()),
                olm_test_observer: observer,
            },
        )
    }

    async fn connect(&self, gateway: &Gateway) -> String {
        self.handle
            .send(NetCommand::Connect {
                address: gateway.address.clone(),
                auto_reconnect: false,
            })
            .await;
        let NetEvent::OlmReady {
            session_id,
            account_id,
        } = event(&self.handle, |event| {
            matches!(event, NetEvent::OlmReady { .. })
        })
        .await
        else {
            unreachable!()
        };
        assert_eq!(account_id, self.account);
        session_id
    }

    async fn disconnect(&self) {
        self.handle.send(NetCommand::Disconnect).await;
        event(&self.handle, |event| {
            matches!(
                event,
                NetEvent::Disconnected {
                    will_retry: false,
                    ..
                }
            )
        })
        .await;
    }

    async fn send(&self, session: &str, other: &Peer, id: &str, content: &str, timestamp: i64) {
        self.handle
            .send(NetCommand::ForSession {
                session_id: session.into(),
                command: Box::new(NetCommand::OlmSend {
                    recipient_account_id: other.account.clone(),
                    message_id: id.into(),
                    content: content.into(),
                    timestamp,
                }),
            })
            .await;
    }
}
