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
use vnox_client::proto::wire;
use vnox_client::util::encoding::hex;

const ISSUER: &str = "8a1495ae-7174-4d22-94a5-080f61aa1691";
const OFFLINE: &str = "Olm-only distinct offline secret 3cd03b37";

#[derive(Default)]
struct Trace {
    armed: bool,
    request: Option<String>,
    attempts: Vec<wire::ToDeviceRequest>,
    receipts: Vec<wire::ToDeviceSendReply>,
}

fn observer(trace: Arc<Mutex<Trace>>) -> Arc<dyn Fn(net::OlmTestEvent) -> bool + Send + Sync> {
    Arc::new(move |event| {
        let mut trace = trace.lock().unwrap();
        match event {
            net::OlmTestEvent::Outgoing(request)
                if matches!(request.body, Some(wire::to_device_request::Body::Send(_))) =>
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
                if let Some(wire::to_device_result::Outcome::Result(wire::ToDeviceReply {
                    body: Some(wire::to_device_reply::Body::Send(receipt)),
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

async fn event(handle: &NetHandle, predicate: impl Fn(&NetEvent) -> bool) -> NetEvent {
    tokio::time::timeout(Duration::from_secs(20), async {
        loop {
            if let Some(value) = handle.try_recv() {
                if predicate(&value) {
                    return value;
                }
                match value {
                    NetEvent::Disconnected { reason, .. } => {
                        panic!("unexpected disconnect: {reason}")
                    }
                    NetEvent::OlmWarning { message, .. } => eprintln!("Olm warning: {message}"),
                    NetEvent::Error { message, .. } => panic!("gateway error: {message}"),
                    _ => {}
                }
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .expect("bounded Olm fixture event")
}

async fn message(peer: &Peer, id: &str, content: &str) {
    let value = event(
        &peer.handle,
        |event| matches!(event, NetEvent::OlmMessage { message, .. } if message.message_id == id),
    )
    .await;
    let NetEvent::OlmMessage { message, .. } = value else {
        unreachable!()
    };
    assert_eq!(message.content, content);
}

async fn directory(peer: &Peer, account: &str) -> Vec<wire::PublicDevice> {
    let request_id = uuid::Uuid::new_v4().to_string();
    peer.handle
        .send(NetCommand::DeviceRequest(wire::DeviceRequest {
            request_id: request_id.clone(),
            body: Some(wire::device_request::Body::List(wire::DeviceList {
                account_id: account.into(),
            })),
        }))
        .await;
    let value = event(
        &peer.handle,
        |event| matches!(event, NetEvent::DeviceResult(result) if result.request_id == request_id),
    )
    .await;
    let NetEvent::DeviceResult(wire::DeviceResult {
        outcome:
            Some(wire::device_result::Outcome::Result(wire::DeviceReply {
                body: Some(wire::device_reply::Body::List(reply)),
            })),
        ..
    }) = value
    else {
        panic!("directory response")
    };
    reply.devices
}

fn store_file(root: &Path) -> PathBuf {
    for entry in std::fs::read_dir(root).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            return store_file(&path);
        }
        if path.extension().is_some_and(|value| value == "olm") {
            return path;
        }
    }
    panic!("Olm snapshot file under {}", root.display())
}

fn assert_ciphertext_only(root: &Path, secrets: &[&str]) {
    assert!(
        root.join("fixture.db").is_file(),
        "actual fixture database must exist"
    );
    let mut scanned = 0;
    for entry in std::fs::read_dir(root).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_string_lossy();
        if path.is_file() && name.starts_with("fixture.db") {
            scanned += 1;
            let bytes = std::fs::read(&path).unwrap();
            for secret in secrets {
                assert!(
                    !bytes
                        .windows(secret.len())
                        .any(|window| window == secret.as_bytes()),
                    "plaintext persisted in {}",
                    path.display()
                );
            }
        }
    }
    assert!(scanned > 0);
}

fn database(gateway: &Gateway) -> serde_json::Value {
    let python = std::env::var_os("VNOX_TEST_PYTHON").unwrap_or_else(|| "python3".into());
    let mut child = Command::new(python)
        .arg(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/unit/olm_inspect.py"
        ))
        .arg(gateway.directory.path().join("fixture.db"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(
            serde_json::to_string(&[
                "Olm-only initial secret",
                "Olm-only encrypted reply",
                OFFLINE,
            ])
            .unwrap()
            .as_bytes(),
        )
        .unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(
        output.status.success(),
        "read-only SQLite inspection failed"
    );
    serde_json::from_slice(&output.stdout).unwrap()
}

async fn drained(gateway: &Gateway, account: &str) {
    tokio::time::timeout(Duration::from_secs(10), async {
        loop {
            if database(gateway)["queue"]
                .as_array()
                .unwrap()
                .iter()
                .all(|row| row["recipient_account_id"] != account)
            {
                return;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    })
    .await
    .expect("successful ACK must dequeue recipient inbox");
}

async fn raw_send(peer: &Peer, request: &wire::ToDeviceRequest) -> wire::ToDeviceSendReply {
    peer.handle
        .send(NetCommand::ToDeviceRequest(request.clone()))
        .await;
    let value = event(&peer.handle, |event| matches!(event, NetEvent::ToDeviceResult(result) if result.request_id == request.request_id)).await;
    let NetEvent::ToDeviceResult(wire::ToDeviceResult {
        outcome:
            Some(wire::to_device_result::Outcome::Result(wire::ToDeviceReply {
                body: Some(wire::to_device_reply::Body::Send(reply)),
            })),
        ..
    }) = value
    else {
        panic!("send receipt")
    };
    reply
}

#[tokio::test]
#[ignore = "requires freshly rebuilt VNOX_GATEWAY_BIN; no real Central account, display or microphone"]
async fn two_native_clients_reply_queue_offline_reopen_and_retry_exact_ciphertext() {
    let gateway = Gateway::start().await;
    let alice = Peer::new("olm-alice", &gateway);
    let mut bob = Peer::new("olm-bob", &gateway);
    let alice_session = alice.connect(&gateway).await;
    let bob_session = bob.connect(&gateway).await;
    let bob_device = directory(&alice, &bob.account).await.remove(0);
    let alice_device = directory(&bob, &alice.account).await.remove(0);

    let initial = uuid::Uuid::new_v4().to_string();
    alice
        .send(
            &alice_session,
            &bob,
            &initial,
            "Olm-only initial secret",
            100,
        )
        .await;
    message(&alice, &initial, "Olm-only initial secret").await;
    message(&bob, &initial, "Olm-only initial secret").await;
    let reply = uuid::Uuid::new_v4().to_string();
    bob.send(
        &bob_session,
        &alice,
        &reply,
        "Olm-only encrypted reply",
        101,
    )
    .await;
    message(&alice, &reply, "Olm-only encrypted reply").await;
    drained(&gateway, &bob.account).await;
    drained(&gateway, &alice.account).await;

    bob.disconnect().await;
    // The offline mapping comes from registered immutable device ownership, not presence.
    alice
        .handle
        .send(NetCommand::DmStart {
            target_user_id: bob.identity.pubkey_hex.clone(),
        })
        .await;
    let dm = event(&alice.handle, |event| {
        matches!(event, NetEvent::DmStart { .. })
    })
    .await;
    assert!(
        matches!(dm, NetEvent::DmStart { other_account_id, .. } if other_account_id == bob.account)
    );
    let offline = uuid::Uuid::new_v4().to_string();
    alice.trace.lock().unwrap().armed = true;
    alice
        .send(&alice_session, &bob, &offline, OFFLINE, 102)
        .await;
    message(&alice, &offline, OFFLINE).await;
    tokio::time::timeout(Duration::from_secs(20), async {
        loop {
            if alice.trace.lock().unwrap().receipts.len() >= 2 {
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .expect("accepted send with first reply lost must timeout and retry");
    let (exact, accepted) = {
        let trace = alice.trace.lock().unwrap();
        assert_eq!(trace.attempts.len(), 2);
        assert_eq!(
            trace.attempts[0], trace.attempts[1],
            "lifecycle retry must preserve UUID, metadata and ciphertext"
        );
        assert_eq!(trace.receipts[0], trace.receipts[1]);
        (trace.attempts[0].clone(), trace.receipts[0].clone())
    };
    let db = database(&gateway);
    let rows = db["queue"].as_array().unwrap();
    assert_eq!(
        rows.len(),
        1,
        "one offline durable delivery after lost-response replay"
    );
    let row = &rows[0];
    let Some(wire::to_device_request::Body::Send(body)) = exact.body.as_ref() else {
        unreachable!()
    };
    assert_eq!(row["request_id"], exact.request_id);
    assert_eq!(row["delivery_id"], accepted.delivery_id);
    assert_eq!(row["sender_account_id"], alice.account);
    assert_eq!(row["sender_device_id"], alice.identity.pubkey_hex);
    assert_eq!(
        row["sender_key"],
        hex::encode(&alice_device.bundle.unwrap().identity_curve25519)
    );
    assert_eq!(row["recipient_account_id"], body.recipient_account_id);
    assert_eq!(row["recipient_device_id"], body.recipient_device_id);
    assert_eq!(row["algorithm"], body.algorithm);
    assert_eq!(
        row["message_type"].as_u64(),
        Some(u64::from(body.message_type))
    );
    assert_eq!(row["ciphertext"], hex::encode(&body.ciphertext));
    assert_eq!(
        db["receipts"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|row| row["request_id"] == exact.request_id && row["kind"] == "send")
            .count(),
        1
    );
    alice.disconnect().await;

    // Reopen the encrypted sender snapshot and recover the original UUID/ciphertext, even if
    // disconnect raced its receipt. This is the same operation, never a new ratchet advance.
    let scope = net::trust::parse_address(&gateway.address).unwrap().key;
    let reopened = {
        let mut store =
            OlmStore::open(store_file(alice.directory.path()), &alice.identity, &scope).unwrap();
        store
            .prepare(&alice.account, &bob_device, &offline, OFFLINE, 102)
            .unwrap()
    };
    assert_eq!(
        reopened, exact,
        "reopen must not advance ratchet or change request"
    );
    alice.connect(&gateway).await;
    let first = raw_send(&alice, &exact).await;
    let second = raw_send(&alice, &exact).await;
    assert_eq!(
        first, second,
        "response-loss replay must reuse the original durable receipt"
    );
    assert_ciphertext_only(
        gateway.directory.path(),
        &[
            "Olm-only initial secret",
            "Olm-only encrypted reply",
            OFFLINE,
        ],
    );

    // A fresh native network handle opens the receiver's persisted Olm account and ratchet.
    bob.handle = Peer::spawn(
        &bob.identity,
        &bob.account,
        bob.directory.path(),
        &gateway,
        None,
    );
    bob.connect(&gateway).await;
    message(&bob, &offline, OFFLINE).await;
    drained(&gateway, &bob.account).await;
    let third = raw_send(&alice, &exact).await;
    assert_eq!(
        first, third,
        "identical retry after ACK must not create a second delivery"
    );
    assert!(database(&gateway)["queue"].as_array().unwrap().is_empty());
    let deadline = tokio::time::Instant::now() + Duration::from_secs(3);
    while tokio::time::Instant::now() < deadline {
        if let Some(NetEvent::OlmMessage { message, .. }) = bob.handle.try_recv() {
            assert_ne!(
                message.message_id, offline,
                "replayed request must not display another incoming message"
            );
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    bob.disconnect().await;
    let store = OlmStore::open(store_file(bob.directory.path()), &bob.identity, &scope).unwrap();
    assert_eq!(
        store
            .history()
            .iter()
            .filter(|message| message.message_id == offline)
            .count(),
        1
    );
    assert!(
        store
            .history()
            .iter()
            .any(|message| message.message_id == initial)
    );
    drop(store);
    alice.disconnect().await;
}
