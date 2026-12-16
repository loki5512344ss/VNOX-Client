#[test]
fn same_device_concurrent_writer_is_refused() -> Result<()> {
    let pair = Pair::new()?;
    assert!(
        OlmStore::open(
            pair.dir.path().join("alice/store"),
            &pair.alice_identity,
            "gateway"
        )
        .is_err()
    );
    Ok(())
}

#[test]
fn failed_persistence_does_not_advance_inbound_or_outbound_ratchets() -> Result<()> {
    let mut pair = Pair::new()?;
    let alice_dir = pair.dir.path().join("alice");
    let saved_alice = pair.dir.path().join("alice_saved");
    std::fs::rename(&alice_dir, &saved_alice)?;
    std::fs::write(&alice_dir, b"block persistence")?;
    assert!(pair.send(ID, "survives failed send").is_err());
    assert!(pair.alice.pending().is_empty());
    std::fs::remove_file(&alice_dir)?;
    std::fs::rename(&saved_alice, &alice_dir)?;
    assert!(pair.send(ID, "survives failed send").is_err());
    drop(pair.alice);
    pair.alice = OlmStore::open(alice_dir.join("store"), &pair.alice_identity, "gateway")?;
    let request = pair.send(ID, "survives failed send")?;
    let env = envelope(&request, &pair.alice_device);
    let bob_dir = pair.dir.path().join("bob");
    let saved_bob = pair.dir.path().join("bob_saved");
    std::fs::rename(&bob_dir, &saved_bob)?;
    std::fs::write(&bob_dir, b"block persistence")?;
    assert!(pair.bob.receive(BOB, &env, &pair.alice_device).is_err());
    assert!(pair.bob.history().is_empty());
    std::fs::remove_file(&bob_dir)?;
    std::fs::rename(&saved_bob, &bob_dir)?;
    assert!(pair.bob.receive(BOB, &env, &pair.alice_device).is_err());
    drop(pair.bob);
    pair.bob = OlmStore::open(bob_dir.join("store"), &pair.bob_identity, "gateway")?;
    assert_eq!(
        pair.bob
            .receive(BOB, &env, &pair.alice_device)?
            .unwrap()
            .content,
        "survives failed send"
    );
    Ok(())
}

#[test]
fn account_binding_and_peer_keys_are_immutable() -> Result<()> {
    let mut pair = Pair::new()?;
    assert!(pair.alice.bind_account(BOB).is_err());
    assert!(
        pair.alice
            .prepare(BOB, &pair.bob_device, ID, "impersonation", 1)
            .is_err()
    );
    let mut changed = pair.bob_device.clone();
    changed.bundle.as_mut().unwrap().identity_ed25519[0] ^= 1;
    assert!(pair.alice.ensure_session(&changed, None).is_err());
    assert!(
        pair.alice
            .prepare(ALICE, &changed, ID, "changed key", 1)
            .is_err()
    );
    assert!(pair.send(ID, &"x".repeat(16384)).is_err());
    Ok(())
}

#[test]
fn simultaneous_initialization_retains_both_sessions() -> Result<()> {
    let mut pair = Pair::new()?;
    let keys = pair.alice.generate_prekeys(1)?;
    pair.bob.ensure_session(&pair.alice_device, keys.first())?;
    let a = pair.send(ID, "alice initial")?;
    let b = pair.bob.prepare(
        BOB,
        &pair.alice_device,
        &uuid::Uuid::new_v4().to_string(),
        "bob initial",
        123,
    )?;
    assert!(
        pair.alice
            .receive(ALICE, &envelope(&b, &pair.bob_device), &pair.bob_device)?
            .is_some()
    );
    assert!(
        pair.bob
            .receive(BOB, &envelope(&a, &pair.alice_device), &pair.alice_device)?
            .is_some()
    );
    let a2 = pair.send(&uuid::Uuid::new_v4().to_string(), "alice followup")?;
    assert_eq!(
        pair.bob
            .receive(BOB, &envelope(&a2, &pair.alice_device), &pair.alice_device)?
            .unwrap()
            .content,
        "alice followup"
    );
    Ok(())
}

#[test]
fn uncertain_prekey_claim_survives_restart_and_clears_only_with_session() -> Result<()> {
    let mut pair = Pair::new()?;
    let claim = pair.bob.pending_claim(&pair.alice_device)?;
    assert_eq!(pair.bob.pending_claim(&pair.alice_device)?, claim);
    drop(pair.bob);
    let mut bob = OlmStore::open(
        pair.dir.path().join("bob/store"),
        &pair.bob_identity,
        "gateway",
    )?;
    assert_eq!(bob.claims(), vec![claim.clone()]);
    assert_eq!(bob.pending_claim(&pair.alice_device)?, claim);
    let keys = pair.alice.generate_prekeys(1)?;
    bob.ensure_session(&pair.alice_device, keys.first())?;
    assert!(bob.claims().is_empty());
    assert!(bob.pending_claim(&pair.alice_device).is_err());
    Ok(())
}

#[test]
fn sender_history_is_durable_and_fanout_has_one_logical_entry() -> Result<()> {
    let mut pair = Pair::new()?;
    pair.send(ID, "my sent history")?;
    assert_eq!(pair.alice.history().len(), 1);
    let identity2 = identity::generate("bob second device");
    let mut bob2 = OlmStore::open(pair.dir.path().join("bob2/store"), &identity2, "gateway")?;
    bob2.bind_account(BOB)?;
    let device = vnox_client::proto::devices::PublicDevice {
        account_id: BOB.into(),
        device_id: identity2.pubkey_hex,
        bundle: Some(bob2.bundle()),
    };
    let keys = bob2.generate_prekeys(1)?;
    pair.alice.ensure_session(&device, keys.first())?;
    pair.alice
        .prepare(ALICE, &device, ID, "my sent history", 123)?;
    assert_eq!(pair.alice.history().len(), 1);
    assert!(
        pair.alice
            .prepare(ALICE, &device, ID, "changed body", 123)
            .is_err()
    );
    drop(pair.alice);
    let alice = OlmStore::open(
        pair.dir.path().join("alice/store"),
        &pair.alice_identity,
        "gateway",
    )?;
    assert_eq!(alice.history()[0].content, "my sent history");
    assert_eq!(alice.pending().len(), 2);
    Ok(())
}

#[test]
fn refill_preserves_claimed_but_not_delivered_private_prekeys() -> Result<()> {
    let mut pair = Pair::new()?;
    let delayed = pair.send(ID, "delayed prekey message")?;
    // Deliberately do not deliver the first message until after local refill pressure.
    for _ in 0..100 {
        if pair.bob.generate_prekeys(100).is_err() {
            break;
        }
    }
    assert!(pair.bob.generate_prekeys(100).is_err());
    assert_eq!(
        pair.bob
            .receive(
                BOB,
                &envelope(&delayed, &pair.alice_device),
                &pair.alice_device
            )?
            .unwrap()
            .content,
        "delayed prekey message"
    );
    Ok(())
}

// Independently construct a remote endpoint so tests can send authenticated but
// semantically invalid payloads and independently encrypted logical duplicates.
fn raw_sender(pair: &mut Pair) -> Result<(vnox_client::proto::devices::PublicDevice, vodozemac::olm::Session)> {
    use vodozemac::{
        Curve25519PublicKey,
        olm::{Account, SessionConfig},
    };
    let account = Account::new();
    let keys = pair.bob.generate_prekeys(1)?;
    let session = account.create_outbound_session(
        SessionConfig::version_1(),
        Curve25519PublicKey::from_slice(
            &pair.bob_device.bundle.as_ref().unwrap().identity_curve25519,
        )?,
        Curve25519PublicKey::from_slice(&keys[0].key)?,
    )?;
    Ok((
        vnox_client::proto::devices::PublicDevice {
            account_id: ALICE.into(),
            device_id: identity::generate("remote").pubkey_hex,
            bundle: Some(vnox_client::proto::devices::DeviceBundle {
                identity_ed25519: account.ed25519_key().as_bytes().to_vec(),
                identity_curve25519: account.curve25519_key().as_bytes().to_vec(),
            }),
        },
        session,
    ))
}

fn raw_payload(
    sender: &vnox_client::proto::devices::PublicDevice,
    recipient: &vnox_client::proto::devices::PublicDevice,
    id: &str,
    content: &str,
) -> serde_json::Value {
    serde_json::json!({
        "version": 1, "message_id": id, "sender_account_id": sender.account_id,
        "sender_device_id": sender.device_id, "recipient_account_id": recipient.account_id,
        "recipient_device_id": recipient.device_id, "content": content, "timestamp": 123,
    })
}

fn raw_envelope(
    session: &mut vodozemac::olm::Session,
    peer: &vnox_client::proto::devices::PublicDevice,
    payload: &serde_json::Value,
) -> Result<vnox_client::proto::devices::ToDeviceEnvelope> {
    let (kind, ciphertext) = session.encrypt(serde_json::to_vec(payload)?)?.to_parts();
    Ok(vnox_client::proto::devices::ToDeviceEnvelope {
        delivery_id: uuid::Uuid::new_v4().to_string(),
        ordinal: "1".into(),
        sender_account_id: peer.account_id.clone(),
        sender_device_id: peer.device_id.clone(),
        sender_key: peer.bundle.as_ref().unwrap().identity_curve25519.clone(),
        algorithm: "ln.encryption.olm.v1".into(),
        message_type: u32::try_from(kind)?,
        ciphertext,
    })
}

#[test]
fn authenticated_wrong_payload_identity_is_rejected_without_consuming_prekey() -> Result<()> {
    let mut pair = Pair::new()?;
    let (sender, mut session) = raw_sender(&mut pair)?;
    let good = raw_payload(&sender, &pair.bob_device, ID, "valid payload");
    let mut wrong = good.clone();
    wrong["recipient_account_id"] = serde_json::json!(ALICE);
    let bad = raw_envelope(&mut session, &sender, &wrong)?;
    assert!(pair.bob.receive(BOB, &bad, &sender).is_err());
    let valid = raw_envelope(&mut session, &sender, &good)?;
    assert_eq!(
        pair.bob.receive(BOB, &valid, &sender)?.unwrap().content,
        "valid payload"
    );
    Ok(())
}
