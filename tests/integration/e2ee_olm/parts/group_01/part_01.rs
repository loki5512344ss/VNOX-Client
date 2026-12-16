use anyhow::Result;
use tempfile::TempDir;
use vnox_client::crypto::identity;
use vnox_client::crypto::store::OlmStore;

const ALICE: &str = "11111111-1111-4111-8111-111111111111";
const BOB: &str = "22222222-2222-4222-8222-222222222222";
const ID: &str = "33333333-3333-4333-8333-333333333333";

struct Pair {
    dir: TempDir,
    alice_identity: identity::Identity,
    bob_identity: identity::Identity,
    alice: OlmStore,
    bob: OlmStore,
    alice_device: vnox_client::proto::devices::PublicDevice,
    bob_device: vnox_client::proto::devices::PublicDevice,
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
        let alice_device = vnox_client::proto::devices::PublicDevice {
            account_id: ALICE.into(),
            device_id: alice_identity.pubkey_hex.clone(),
            bundle: Some(alice.bundle()),
        };
        let bob_device = vnox_client::proto::devices::PublicDevice {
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

    fn send(&mut self, id: &str, content: &str) -> Result<vnox_client::proto::devices::ToDeviceRequest> {
        self.alice
            .prepare(ALICE, &self.bob_device, id, content, 123)
    }
}

fn envelope(
    request: &vnox_client::proto::devices::ToDeviceRequest,
    sender: &vnox_client::proto::devices::PublicDevice,
) -> vnox_client::proto::devices::ToDeviceEnvelope {
    let Some(vnox_client::proto::devices::to_device_request::Body::Send(body)) = &request.body else {
        panic!("expected send")
    };
    vnox_client::proto::devices::ToDeviceEnvelope {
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
