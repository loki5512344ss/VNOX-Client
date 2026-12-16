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

async fn directory(peer: &Peer, account: &str) -> Vec<crate::proto::devices::PublicDevice> {
    let request_id = uuid::Uuid::new_v4().to_string();
    peer.handle
        .send(NetCommand::DeviceRequest(crate::proto::devices::DeviceRequest {
            request_id: request_id.clone(),
            body: Some(crate::proto::devices::device_request::Body::List(crate::proto::devices::DeviceList {
                account_id: account.into(),
            })),
        }))
        .await;
    let value = event(
        &peer.handle,
        |event| matches!(event, NetEvent::DeviceResult(result) if result.request_id == request_id),
    )
    .await;
    let NetEvent::DeviceResult(crate::proto::devices::DeviceResult {
        outcome:
            Some(crate::proto::devices::device_result::Outcome::Result(crate::proto::devices::DeviceReply {
                body: Some(crate::proto::devices::device_reply::Body::List(reply)),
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

async fn raw_send(peer: &Peer, request: &crate::proto::devices::ToDeviceRequest) -> crate::proto::devices::ToDeviceSendReply {
    peer.handle
        .send(NetCommand::ToDeviceRequest(request.clone()))
        .await;
    let value = event(&peer.handle, |event| matches!(event, NetEvent::ToDeviceResult(result) if result.request_id == request.request_id)).await;
    let NetEvent::ToDeviceResult(crate::proto::devices::ToDeviceResult {
        outcome:
            Some(crate::proto::devices::to_device_result::Outcome::Result(crate::proto::devices::ToDeviceReply {
                body: Some(crate::proto::devices::to_device_reply::Body::Send(reply)),
            })),
        ..
    }) = value
    else {
        panic!("send receipt")
    };
    reply
}
