use anyhow::Result;
use tempfile::TempDir;
use vnox_client::crypto::identity;
use vnox_client::crypto::store::OlmStore;
use vnox_client::proto::wire;

const ALICE: &str = "11111111-1111-4111-8111-111111111111";
const BOB: &str = "22222222-2222-4222-8222-222222222222";
const ID: &str = "33333333-3333-4333-8333-333333333333";

struct Pair {
    dir: TempDir,
    alice_identity: identity::Identity,
    bob_identity: identity::Identity,
    alice: OlmStore,
    bob: OlmStore,
    alice_device: wire::PublicDevice,
    bob_device: wire::PublicDevice,
}

impl Pair {
    fn new() -> Result<Self> {
        let dir = tempfile::tempdir()?;
        let alice_identity = identity::generate("alice");
        let bob_identity = identity::generate("bob");
        let mut alice = OlmStore::open(dir.path().join("alice/store"), &alice_identity, "gateway")?;
        let mut bob = OlmStore::open(dir.path().join("bob/store"), &bob_identity, "gateway")?;
        alice.bind_account(ALICE)?;
        bob.bind_account(BOB)?;
        let alice_device = wire::PublicDevice {
            account_id: ALICE.into(),
            device_id: alice_identity.pubkey_hex.clone(),
            bundle: Some(alice.bundle()),
        };
        let bob_device = wire::PublicDevice {
            account_id: BOB.into(),
            device_id: bob_identity.pubkey_hex.clone(),
            bundle: Some(bob.bundle()),
        };
        let keys = bob.generate_prekeys(1)?;
        alice.ensure_session(&bob_device, keys.first())?;
        Ok(Self {
            dir,
            alice_identity,
            bob_identity,
            alice,
            bob,
            alice_device,
            bob_device,
        })
    }

    fn send(&mut self, id: &str, content: &str) -> Result<wire::ToDeviceRequest> {
        self.alice
            .prepare(ALICE, &self.bob_device, id, content, 123)
    }
}

fn envelope(
    request: &wire::ToDeviceRequest,
    sender: &wire::PublicDevice,
) -> wire::ToDeviceEnvelope {
    let Some(wire::to_device_request::Body::Send(body)) = &request.body else {
        panic!("expected send")
    };
    wire::ToDeviceEnvelope {
        delivery_id: uuid::Uuid::new_v4().to_string(),
        ordinal: "1".into(),
        sender_account_id: sender.account_id.clone(),
        sender_device_id: sender.device_id.clone(),
        sender_key: sender.bundle.as_ref().unwrap().identity_curve25519.clone(),
        algorithm: body.algorithm.clone(),
        message_type: body.message_type,
        ciphertext: body.ciphertext.clone(),
    }
}

#[test]
fn initial_reply_and_restarted_sessions_roundtrip() -> Result<()> {
    let mut pair = Pair::new()?;
    let request = pair.send(ID, "secret initial")?;
    let env = envelope(&request, &pair.alice_device);
    let msg = pair.bob.receive(BOB, &env, &pair.alice_device)?.unwrap();
    assert_eq!(msg.message_id, ID);
    assert_eq!(msg.content, "secret initial");
    assert_eq!(msg.sender_account_id, ALICE);
    let reply = pair.bob.prepare(
        BOB,
        &pair.alice_device,
        &uuid::Uuid::new_v4().to_string(),
        "reply",
        124,
    )?;
    assert_eq!(
        pair.alice
            .receive(ALICE, &envelope(&reply, &pair.bob_device), &pair.bob_device)?
            .unwrap()
            .content,
        "reply"
    );
    drop(pair.alice);
    drop(pair.bob);
    let mut alice = OlmStore::open(
        pair.dir.path().join("alice/store"),
        &pair.alice_identity,
        "gateway",
    )?;
    let mut bob = OlmStore::open(
        pair.dir.path().join("bob/store"),
        &pair.bob_identity,
        "gateway",
    )?;
    let request = alice.prepare(
        ALICE,
        &pair.bob_device,
        &uuid::Uuid::new_v4().to_string(),
        "after restart",
        125,
    )?;
    assert_eq!(
        bob.receive(
            BOB,
            &envelope(&request, &pair.alice_device),
            &pair.alice_device
        )?
        .unwrap()
        .content,
        "after restart"
    );
    assert_eq!(bob.history().len(), 3);
    Ok(())
}

#[test]
fn ciphertext_and_identity_tampering_do_not_consume_ratchet() -> Result<()> {
    let mut pair = Pair::new()?;
    let request = pair.send(ID, "authentic")?;
    let env = envelope(&request, &pair.alice_device);
    let mut bad = env.clone();
    bad.ciphertext[0] ^= 1;
    assert!(pair.bob.receive(BOB, &bad, &pair.alice_device).is_err());
    let mut bad = env.clone();
    bad.sender_account_id = BOB.into();
    assert!(pair.bob.receive(BOB, &bad, &pair.alice_device).is_err());
    assert!(pair.bob.receive(ALICE, &env, &pair.alice_device).is_err());
    assert_eq!(
        pair.bob
            .receive(BOB, &env, &pair.alice_device)?
            .unwrap()
            .content,
        "authentic"
    );
    Ok(())
}

#[test]
fn delivery_replays_are_durable_and_changed_envelopes_are_rejected() -> Result<()> {
    let mut pair = Pair::new()?;
    let request = pair.send(ID, "only once")?;
    let env = envelope(&request, &pair.alice_device);
    assert!(pair.bob.receive(BOB, &env, &pair.alice_device)?.is_some());
    assert!(pair.bob.receive(BOB, &env, &pair.alice_device)?.is_none());
    drop(pair.bob);
    let mut bob = OlmStore::open(
        pair.dir.path().join("bob/store"),
        &pair.bob_identity,
        "gateway",
    )?;
    assert!(bob.receive(BOB, &env, &pair.alice_device)?.is_none());
    let mut forged = env.clone();
    forged.ciphertext.push(0);
    assert!(bob.receive(BOB, &forged, &pair.alice_device).is_err());
    assert_eq!(bob.history().len(), 1);
    Ok(())
}

#[test]
fn outbox_retains_exact_ciphertext_uuid_and_logical_body_after_restart() -> Result<()> {
    let mut pair = Pair::new()?;
    let request = pair.send(ID, "retry this")?;
    assert_eq!(pair.send(ID, "retry this")?, request);
    assert!(pair.send(ID, "changed body").is_err());
    drop(pair.alice);
    let mut alice = OlmStore::open(
        pair.dir.path().join("alice/store"),
        &pair.alice_identity,
        "gateway",
    )?;
    assert_eq!(alice.pending(), vec![request.clone()]);
    assert_eq!(
        alice.prepare(ALICE, &pair.bob_device, ID, "retry this", 123)?,
        request
    );
    alice.confirm_sent(&request.request_id)?;
    assert!(alice.pending().is_empty());
    assert!(
        alice
            .prepare(ALICE, &pair.bob_device, ID, "changed after confirm", 123)
            .is_err()
    );
    Ok(())
}

#[test]
fn encrypted_snapshot_has_private_permissions_and_never_contains_plaintext() -> Result<()> {
    #[cfg(unix)]
    use std::os::unix::fs::PermissionsExt;
    let mut pair = Pair::new()?;
    let request = pair.send(ID, "DISTINCTIVE secret plaintext not for disk")?;
    pair.bob.receive(
        BOB,
        &envelope(&request, &pair.alice_device),
        &pair.alice_device,
    )?;
    for name in ["alice", "bob"] {
        let parent = pair.dir.path().join(name);
        let path = parent.join("store");
        let bytes = std::fs::read(&path)?;
        assert!(!String::from_utf8_lossy(&bytes).contains("DISTINCTIVE"));
        #[cfg(unix)]
        assert_eq!(std::fs::metadata(path)?.permissions().mode() & 0o777, 0o600);
        #[cfg(unix)]
        assert_eq!(
            std::fs::metadata(parent)?.permissions().mode() & 0o777,
            0o700
        );
    }
    Ok(())
}

#[test]
fn corrupt_store_and_wrong_key_or_scope_fail_closed() -> Result<()> {
    let pair = Pair::new()?;
    let path = pair.dir.path().join("alice/store");
    drop(pair.alice);
    assert!(OlmStore::open(&path, &pair.alice_identity, "another gateway").is_err());
    assert!(OlmStore::open(&path, &pair.bob_identity, "gateway").is_err());
    let mut bytes = std::fs::read(&path)?;
    *bytes.last_mut().unwrap() ^= 1;
    std::fs::write(&path, &bytes)?;
    assert!(OlmStore::open(&path, &pair.alice_identity, "gateway").is_err());
    assert_eq!(std::fs::read(path)?, bytes);
    Ok(())
}

#[test]
fn generated_prekeys_never_reuse_ids_or_key_material_after_reopen() -> Result<()> {
    let mut pair = Pair::new()?;
    let first = pair.bob.generate_prekeys(2)?;
    drop(pair.bob);
    let mut bob = OlmStore::open(
        pair.dir.path().join("bob/store"),
        &pair.bob_identity,
        "gateway",
    )?;
    let second = bob.generate_prekeys(2)?;
    assert!(second[0].key_id.parse::<u64>()? > first[1].key_id.parse::<u64>()?);
    assert!(
        second
            .iter()
            .all(|new| first.iter().all(|old| new.key != old.key))
    );
    assert!(bob.generate_prekeys(0).is_err());
    assert!(bob.generate_prekeys(101).is_err());
    Ok(())
}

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
    let device = wire::PublicDevice {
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
fn raw_sender(pair: &mut Pair) -> Result<(wire::PublicDevice, vodozemac::olm::Session)> {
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
        wire::PublicDevice {
            account_id: ALICE.into(),
            device_id: identity::generate("remote").pubkey_hex,
            bundle: Some(wire::DeviceBundle {
                identity_ed25519: account.ed25519_key().as_bytes().to_vec(),
                identity_curve25519: account.curve25519_key().as_bytes().to_vec(),
            }),
        },
        session,
    ))
}

fn raw_payload(
    sender: &wire::PublicDevice,
    recipient: &wire::PublicDevice,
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
    peer: &wire::PublicDevice,
    payload: &serde_json::Value,
) -> Result<wire::ToDeviceEnvelope> {
    let (kind, ciphertext) = session.encrypt(serde_json::to_vec(payload)?)?.to_parts();
    Ok(wire::ToDeviceEnvelope {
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
    let sender = wire::PublicDevice {
        account_id: ALICE.into(),
        device_id: identity::generate("many sessions").pubkey_hex,
        bundle: Some(wire::DeviceBundle {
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

fn second_bob(pair: &Pair) -> Result<(OlmStore, wire::PublicDevice)> {
    let identity = identity::generate("bob second device");
    let mut store = OlmStore::open(
        pair.dir.path().join("second-bob/store"),
        &identity,
        "gateway",
    )?;
    store.bind_account(BOB)?;
    let device = wire::PublicDevice {
        account_id: BOB.into(),
        device_id: identity.pubkey_hex,
        bundle: Some(store.bundle()),
    };
    Ok((store, device))
}

fn chain_index(request: &wire::ToDeviceRequest) -> Result<u64> {
    use vodozemac::olm::OlmMessage;
    let Some(wire::to_device_request::Body::Send(send)) = &request.body else {
        panic!("expected send")
    };
    Ok(
        match OlmMessage::from_parts(usize::try_from(send.message_type)?, &send.ciphertext)? {
            OlmMessage::PreKey(key) => key.message().chain_index(),
            OlmMessage::Normal(message) => message.chain_index(),
        },
    )
}

#[test]
fn atomic_fanout_commits_all_ciphertexts_and_one_history_and_reopens_exactly() -> Result<()> {
    let mut pair = Pair::new()?;
    let (mut second, device) = second_bob(&pair)?;
    let keys = second.generate_prekeys(1)?;
    pair.alice.ensure_session(&device, keys.first())?;
    let peers = vec![pair.bob_device.clone(), device.clone()];
    let requests = pair
        .alice
        .prepare_fanout(ALICE, &peers, ID, "atomic fanout", 123)?;
    assert_eq!(requests.len(), 2);
    assert_ne!(requests[0].request_id, requests[1].request_id);
    assert_ne!(requests[0].body, requests[1].body);
    assert_eq!(pair.alice.pending(), requests);
    assert_eq!(pair.alice.history().len(), 1);
    assert_eq!(
        pair.bob
            .receive(
                BOB,
                &envelope(&requests[0], &pair.alice_device),
                &pair.alice_device
            )?
            .unwrap()
            .message_id,
        ID
    );
    assert_eq!(
        second
            .receive(
                BOB,
                &envelope(&requests[1], &pair.alice_device),
                &pair.alice_device
            )?
            .unwrap()
            .message_id,
        ID
    );
    drop(pair.alice);
    let mut alice = OlmStore::open(
        pair.dir.path().join("alice/store"),
        &pair.alice_identity,
        "gateway",
    )?;
    assert_eq!(alice.pending(), requests);
    assert_eq!(
        alice.prepare_fanout(ALICE, &peers, ID, "atomic fanout", 123)?,
        requests
    );
    assert_eq!(alice.history().len(), 1);
    Ok(())
}

#[test]
fn failed_second_fanout_target_changes_no_ratchet_outbox_history_or_disk() -> Result<()> {
    let mut pair = Pair::new()?;
    let (mut second, device) = second_bob(&pair)?;
    let path = pair.dir.path().join("alice/store");
    let before = std::fs::read(&path)?;
    let peers = vec![pair.bob_device.clone(), device.clone()];
    assert!(
        pair.alice
            .prepare_fanout(ALICE, &peers, ID, "no partial send", 123)
            .is_err()
    );
    assert_eq!(std::fs::read(&path)?, before);
    assert!(pair.alice.pending().is_empty());
    assert!(pair.alice.history().is_empty());
    let mut invalid = device.clone();
    invalid.bundle.as_mut().unwrap().identity_curve25519.pop();
    assert!(
        pair.alice
            .prepare_fanout(
                ALICE,
                &[pair.bob_device.clone(), invalid],
                ID,
                "no partial send",
                123
            )
            .is_err()
    );
    let keys = second.generate_prekeys(1)?;
    pair.alice.ensure_session(&device, keys.first())?;
    let requests = pair
        .alice
        .prepare_fanout(ALICE, &peers, ID, "no partial send", 123)?;
    assert_eq!(chain_index(&requests[0])?, 0);
    assert_eq!(chain_index(&requests[1])?, 0);
    Ok(())
}

#[test]
fn failed_fanout_persistence_poison_requires_reopen_without_partial_requests() -> Result<()> {
    let mut pair = Pair::new()?;
    let (mut second, device) = second_bob(&pair)?;
    let keys = second.generate_prekeys(1)?;
    pair.alice.ensure_session(&device, keys.first())?;
    let peers = vec![pair.bob_device.clone(), device];
    let parent = pair.dir.path().join("alice");
    let saved = pair.dir.path().join("alice_saved");
    std::fs::rename(&parent, &saved)?;
    std::fs::write(&parent, b"block snapshot commit")?;
    assert!(
        pair.alice
            .prepare_fanout(ALICE, &peers, ID, "all or none", 123)
            .is_err()
    );
    assert!(pair.alice.pending().is_empty());
    assert!(pair.alice.history().is_empty());
    std::fs::remove_file(&parent)?;
    std::fs::rename(&saved, &parent)?;
    assert!(
        pair.alice
            .prepare_fanout(ALICE, &peers, ID, "all or none", 123)
            .is_err()
    );
    drop(pair.alice);
    let mut alice = OlmStore::open(parent.join("store"), &pair.alice_identity, "gateway")?;
    assert!(alice.pending().is_empty());
    let requests = alice.prepare_fanout(ALICE, &peers, ID, "all or none", 123)?;
    assert!(
        requests
            .iter()
            .all(|request| chain_index(request).unwrap() == 0)
    );
    assert_eq!(alice.history().len(), 1);
    Ok(())
}

#[test]
fn fanout_reuses_confirmed_and_pending_requests_without_duplicate_history() -> Result<()> {
    let mut pair = Pair::new()?;
    let first = pair.send(ID, "same fanout")?;
    pair.alice.confirm_sent(&first.request_id)?;
    let (mut second, device) = second_bob(&pair)?;
    let keys = second.generate_prekeys(1)?;
    pair.alice.ensure_session(&device, keys.first())?;
    let peers = vec![pair.bob_device.clone(), device];
    let requests = pair
        .alice
        .prepare_fanout(ALICE, &peers, ID, "same fanout", 123)?;
    assert_eq!(requests[0], first);
    assert_eq!(pair.alice.pending(), vec![requests[1].clone()]);
    assert_eq!(pair.alice.history().len(), 1);
    let history_before = pair.alice.history();
    assert_eq!(
        pair.alice
            .prepare_fanout(ALICE, &peers, ID, "same fanout", 123)?,
        requests
    );
    // Clock checkpoints may rewrite encrypted snapshot bytes, but never request
    // UUID/body/status, ratchets or logical history on a cached retry.
    assert_eq!(pair.alice.history(), history_before);
    assert_eq!(pair.alice.pending(), vec![requests[1].clone()]);
    assert!(
        pair.alice
            .prepare_fanout(ALICE, &peers, ID, "changed fanout", 123)
            .is_err()
    );
    Ok(())
}

#[test]
fn fanout_rejects_empty_duplicate_oversized_and_cross_account_targets() -> Result<()> {
    let mut pair = Pair::new()?;
    assert!(
        pair.alice
            .prepare_fanout(ALICE, &[], ID, "bad fanout", 123)
            .is_err()
    );
    assert!(
        pair.alice
            .prepare_fanout(
                ALICE,
                &[pair.bob_device.clone(), pair.bob_device.clone()],
                ID,
                "bad fanout",
                123
            )
            .is_err()
    );
    assert!(
        pair.alice
            .prepare_fanout(
                ALICE,
                &vec![pair.bob_device.clone(); 17],
                ID,
                "bad fanout",
                123
            )
            .is_err()
    );
    let mut unrelated = pair.bob_device.clone();
    unrelated.account_id = ALICE.into();
    unrelated.device_id = identity::generate("unrelated").pubkey_hex;
    assert!(
        pair.alice
            .prepare_fanout(
                ALICE,
                &[pair.bob_device.clone(), unrelated],
                ID,
                "bad fanout",
                123
            )
            .is_err()
    );
    assert!(pair.alice.pending().is_empty());
    assert!(pair.alice.history().is_empty());
    Ok(())
}

#[cfg(unix)]
#[test]
fn every_new_store_directory_is_private_for_nested_file_paths() -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir()?;
    let identity = identity::generate("nested store");
    let path = dir.path().join("private/scoped/device/store");
    let _store = OlmStore::open(path, &identity, "gateway")?;
    for relative in ["private", "private/scoped", "private/scoped/device"] {
        assert_eq!(
            std::fs::metadata(dir.path().join(relative))?
                .permissions()
                .mode()
                & 0o777,
            0o700
        );
    }
    Ok(())
}
