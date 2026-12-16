#[test]
fn logical_dedup_commits_new_ratchet_and_delivery_before_ack() -> Result<()> {
    let mut pair = Pair::new()?;
    let (sender, mut session) = raw_sender(&mut pair)?;
    let payload = raw_payload(&sender, &pair.bob_device, ID, "one logical message");
    let first = raw_envelope(&mut session, &sender, &payload)?;
    assert!(pair.bob.receive(BOB, &first, &sender)?.is_some());
    let duplicate = raw_envelope(&mut session, &sender, &payload)?;
    assert!(pair.bob.receive(BOB, &duplicate, &sender)?.is_none());
    drop(pair.bob);
    let mut bob = OlmStore::open(
        pair.dir.path().join("bob/store"),
        &pair.bob_identity,
        "gateway",
    )?;
    assert!(bob.receive(BOB, &duplicate, &sender)?.is_none());
    assert_eq!(bob.history().len(), 1);
    let next = raw_payload(
        &sender,
        &pair.bob_device,
        &uuid::Uuid::new_v4().to_string(),
        "next ratchet",
    );
    assert_eq!(
        bob.receive(BOB, &raw_envelope(&mut session, &sender, &next)?, &sender)?
            .unwrap()
            .content,
        "next ratchet"
    );
    Ok(())
}

#[test]
fn changed_logical_payload_rejects_without_committing_decryption() -> Result<()> {
    let mut pair = Pair::new()?;
    let (sender, mut session) = raw_sender(&mut pair)?;
    let original = raw_payload(&sender, &pair.bob_device, ID, "original");
    pair.bob.receive(
        BOB,
        &raw_envelope(&mut session, &sender, &original)?,
        &sender,
    )?;
    let altered = raw_payload(&sender, &pair.bob_device, ID, "altered");
    let bad = raw_envelope(&mut session, &sender, &altered)?;
    assert!(pair.bob.receive(BOB, &bad, &sender).is_err());
    let valid = raw_payload(
        &sender,
        &pair.bob_device,
        &uuid::Uuid::new_v4().to_string(),
        "still works",
    );
    assert!(
        pair.bob
            .receive(BOB, &raw_envelope(&mut session, &sender, &valid)?, &sender)?
            .is_some()
    );
    assert_eq!(pair.bob.history().len(), 2);
    Ok(())
}

fn age_snapshot(path: &std::path::Path, identity: &identity::Identity) -> Result<()> {
    use chacha20poly1305::{
        ChaCha20Poly1305, KeyInit, Nonce,
        aead::{Aead, Payload},
    };
    use hkdf::Hkdf;
    use sha2::Sha256;
    // Edit the encrypted fixture only after closing the store. This legacy
    // steady-clock test also exercises loading the persisted request timestamps.
    let header = b"VNOX-OLM-SNAPSHOT-v1\0";
    let mut key = [0; 32];
    Hkdf::<Sha256>::new(
        Some(b"VNOX-OLM-STORE-v1\0"),
        &identity.signing_key().unwrap().to_bytes(),
    )
    .expand(b"gateway", &mut key)?;
    let cipher = ChaCha20Poly1305::new_from_slice(&key)?;
    let bytes = std::fs::read(path)?;
    let nonce = Nonce::try_from(&bytes[header.len()..header.len() + 12])?;
    let plain = cipher
        .decrypt(
            &nonce,
            Payload {
                msg: &bytes[header.len() + 12..],
                aad: header,
            },
        )
        .map_err(|_| anyhow::anyhow!("fixture decrypt failed"))?;
    let mut snapshot: serde_json::Value = serde_json::from_slice(&plain)?;
    let now = i64::try_from(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)?
            .as_millis(),
    )?;
    for collection in ["sends", "claims"] {
        for entry in snapshot[collection].as_array_mut().unwrap() {
            entry["created_at"] = serde_json::json!(now - 604_800_001);
        }
    }
    let nonce: [u8; 12] = rand::random();
    let encrypted = cipher
        .encrypt(
            &Nonce::from(nonce),
            Payload {
                msg: &serde_json::to_vec(&snapshot)?,
                aad: header,
            },
        )
        .map_err(|_| anyhow::anyhow!("fixture encrypt failed"))?;
    let mut output = header.to_vec();
    output.extend_from_slice(&nonce);
    output.extend_from_slice(&encrypted);
    std::fs::write(path, output)?;
    Ok(())
}

#[test]
fn expired_uncertain_sends_and_claims_are_retained_but_never_retried() -> Result<()> {
    let mut pair = Pair::new()?;
    pair.send(ID, "expired uncertain send")?;
    pair.bob.pending_claim(&pair.alice_device)?;
    drop(pair.alice);
    drop(pair.bob);
    let alice_path = pair.dir.path().join("alice/store");
    let bob_path = pair.dir.path().join("bob/store");
    age_snapshot(&alice_path, &pair.alice_identity)?;
    age_snapshot(&bob_path, &pair.bob_identity)?;
    let mut alice = OlmStore::open(&alice_path, &pair.alice_identity, "gateway")?;
    let mut bob = OlmStore::open(&bob_path, &pair.bob_identity, "gateway")?;
    assert!(alice.pending().is_empty());
    assert!(bob.claims().is_empty());
    assert!(
        alice
            .prepare(ALICE, &pair.bob_device, ID, "expired uncertain send", 123)
            .is_err()
    );
    assert!(bob.pending_claim(&pair.alice_device).is_err());
    assert_eq!(alice.history()[0].content, "expired uncertain send");
    Ok(())
}

#[test]
fn unbound_or_locked_identity_cannot_mutate_olm_state() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut identity = identity::generate("locked");
    let mut store = OlmStore::open(dir.path().join("store"), &identity, "gateway")?;
    assert!(store.generate_prekeys(1).is_err());
    store.bind_account(ALICE)?;
    store.generate_prekeys(1)?;
    drop(store);
    identity.privkey_hex = None;
    assert!(OlmStore::open(dir.path().join("store"), &identity, "gateway").is_err());
    Ok(())
}

#[test]
fn late_claim_response_clears_saved_claim_even_after_inbound_session_arrives() -> Result<()> {
    let mut pair = Pair::new()?;
    pair.bob.pending_claim(&pair.alice_device)?;
    let response = pair.alice.generate_prekeys(1)?;
    let request = pair.send(ID, "simultaneous bootstrap")?;
    pair.bob.receive(
        BOB,
        &envelope(&request, &pair.alice_device),
        &pair.alice_device,
    )?;
    pair.bob
        .ensure_session(&pair.alice_device, response.first())?;
    assert!(pair.bob.claims().is_empty());
    Ok(())
}

#[test]
fn session_cap_refuses_new_sessions_without_losing_retained_ratchets() -> Result<()> {
    use vodozemac::{
        Curve25519PublicKey,
        olm::{Account, SessionConfig},
    };
    let mut pair = Pair::new()?;
    let account = Account::new();
    let sender = vnox_client::proto::devices::PublicDevice {
        account_id: ALICE.into(),
        device_id: identity::generate("many sessions").pubkey_hex,
        bundle: Some(vnox_client::proto::devices::DeviceBundle {
            identity_ed25519: account.ed25519_key().as_bytes().to_vec(),
            identity_curve25519: account.curve25519_key().as_bytes().to_vec(),
        }),
    };
    let mut first = None;
    for index in 0..17 {
        let key = pair.bob.generate_prekeys(1)?.remove(0);
        let mut session = account.create_outbound_session(
            SessionConfig::version_1(),
            Curve25519PublicKey::from_slice(
                &pair.bob_device.bundle.as_ref().unwrap().identity_curve25519,
            )?,
            Curve25519PublicKey::from_slice(&key.key)?,
        )?;
        let payload = raw_payload(
            &sender,
            &pair.bob_device,
            &uuid::Uuid::new_v4().to_string(),
            "new session",
        );
        let env = raw_envelope(&mut session, &sender, &payload)?;
        let result = pair.bob.receive(BOB, &env, &sender);
        if index < 16 {
            assert!(result?.is_some());
        } else {
            assert!(result.is_err());
        }
        if index == 0 {
            first = Some(session);
        }
    }
    let payload = raw_payload(
        &sender,
        &pair.bob_device,
        &uuid::Uuid::new_v4().to_string(),
        "old session still decrypts",
    );
    assert_eq!(
        pair.bob
            .receive(
                BOB,
                &raw_envelope(first.as_mut().unwrap(), &sender, &payload)?,
                &sender
            )?
            .unwrap()
            .content,
        "old session still decrypts"
    );
    Ok(())
}

fn second_bob(pair: &Pair) -> Result<(OlmStore, vnox_client::proto::devices::PublicDevice)> {
    let identity = identity::generate("bob second device");
    let mut store = OlmStore::open(
        pair.dir.path().join("second-bob/store"),
        &identity,
        "gateway",
    )?;
    store.bind_account(BOB)?;
    let device = vnox_client::proto::devices::PublicDevice {
        account_id: BOB.into(),
        device_id: identity.pubkey_hex,
        bundle: Some(store.bundle()),
    };
    Ok((store, device))
}

fn chain_index(request: &vnox_client::proto::devices::ToDeviceRequest) -> Result<u64> {
    use vodozemac::olm::OlmMessage;
    let Some(vnox_client::proto::devices::to_device_request::Body::Send(send)) = &request.body else {
        panic!("expected send")
    };
    Ok(
        match OlmMessage::from_parts(usize::try_from(send.message_type)?, &send.ciphertext)? {
            OlmMessage::PreKey(key) => key.message().chain_index(),
            OlmMessage::Normal(message) => message.chain_index(),
        },
    )
}
