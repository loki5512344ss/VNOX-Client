#![allow(
    clippy::unwrap_used,
    reason = "Test fixtures fail immediately when setup or asserted invariants are invalid."
)]

use vnox_client::crypto::{identity, store::OlmStore};

const OWN: &str = "11111111-1111-4111-8111-111111111111";
const PEER: &str = "22222222-2222-4222-8222-222222222222";

#[test]
fn trust_replacement_is_explicit_exact_and_persisted() {
    let directory = tempfile::tempdir().unwrap();
    let identity = identity::generate("owner");
    let path = directory.path().join("owner");
    let mut store = OlmStore::open(&path, &identity, "fixture").unwrap();
    store.bind_account(OWN).unwrap();
    let peer_identity = identity::generate("peer");
    let mut peer_store =
        OlmStore::open(directory.path().join("peer"), &peer_identity, "fixture").unwrap();
    peer_store.bind_account(PEER).unwrap();
    let old = vnox_client::proto::devices::PublicDevice {
        account_id: PEER.into(),
        device_id: peer_identity.pubkey_hex.clone(),
        bundle: Some(peer_store.bundle()),
    };
    let prekey = peer_store.generate_prekeys(1).unwrap().remove(0);
    store.ensure_session(&old, Some(&prekey)).unwrap();
    let replacement_identity = identity::generate("replacement");
    let replacement_store = OlmStore::open(
        directory.path().join("replacement"),
        &replacement_identity,
        "fixture",
    )
    .unwrap();
    let new = vnox_client::proto::devices::PublicDevice {
        bundle: Some(replacement_store.bundle()),
        ..old.clone()
    };
    assert!(store.ensure_session(&new, None).is_err());
    assert_eq!(store.identity_change(&new), Some(old.clone()));
    assert!(
        store.trust_device(&new, &old).is_err(),
        "stale expected key cannot authorize trust"
    );
    store.trust_device(&old, &new).unwrap();
    assert!(!store.has_session(PEER, &old.device_id));
    assert!(store.identity_change(&new).is_none());
    assert_eq!(store.identity_change(&old), Some(new.clone()));
    drop(store);
    let reopened = OlmStore::open(path, &identity, "fixture").unwrap();
    assert_eq!(reopened.identity_change(&old), Some(new));
}

#[test]
fn trust_cannot_replace_peer_with_uncertain_ciphertext() {
    let directory = tempfile::tempdir().unwrap();
    let identity = identity::generate("owner");
    let mut store = OlmStore::open(directory.path().join("owner"), &identity, "fixture").unwrap();
    store.bind_account(OWN).unwrap();
    let peer_identity = identity::generate("peer");
    let mut peer_store =
        OlmStore::open(directory.path().join("peer"), &peer_identity, "fixture").unwrap();
    peer_store.bind_account(PEER).unwrap();
    let old = vnox_client::proto::devices::PublicDevice {
        account_id: PEER.into(),
        device_id: peer_identity.pubkey_hex,
        bundle: Some(peer_store.bundle()),
    };
    store
        .ensure_session(
            &old,
            Some(&peer_store.generate_prekeys(1).unwrap().remove(0)),
        )
        .unwrap();
    let request = store
        .prepare(OWN, &old, &uuid::Uuid::new_v4().to_string(), "retained", 1)
        .unwrap();
    let mut new = old.clone();
    new.bundle.as_mut().unwrap().identity_curve25519[0] ^= 1;
    assert!(store.trust_device(&old, &new).is_err());
    assert_eq!(store.pending(), vec![request]);
    assert!(store.identity_change(&old).is_none());
}
