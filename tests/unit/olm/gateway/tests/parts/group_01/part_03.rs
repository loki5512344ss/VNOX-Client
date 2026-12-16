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
    let Some(crate::proto::devices::to_device_request::Body::Send(body)) = exact.body.as_ref() else {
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
