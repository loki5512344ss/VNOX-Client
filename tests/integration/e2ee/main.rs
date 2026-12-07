//! Invalid AUTH identities must fail before any Olm account is created.
//! Olm roundtrips and durable ratchets are covered in `e2ee_olm.rs`.

use std::panic::catch_unwind;

use vnox_client::crypto::identity;
use vnox_client::crypto::store::OlmStore;

#[test]
fn missing_signing_key_is_rejected_without_panicking_or_creating_store() -> anyhow::Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("store");
    let identity = identity::Identity {
        nickname: "incomplete".into(),
        pubkey_hex: String::new(),
        privkey_hex: None,
    };
    let result = catch_unwind(|| OlmStore::open(&path, &identity, "gateway"));
    assert!(result.is_ok_and(|result| result.is_err()));
    assert!(!path.exists());
    Ok(())
}

#[test]
fn mismatched_auth_public_key_cannot_create_or_reset_olm_account() -> anyhow::Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("store");
    let mut identity = identity::generate("mismatched");
    let other = identity::generate("other");
    identity.pubkey_hex = other.pubkey_hex;
    let result = catch_unwind(|| OlmStore::open(&path, &identity, "gateway"));
    assert!(result.is_ok_and(|result| result.is_err()));
    assert!(!path.exists());
    Ok(())
}

#[test]
fn malformed_auth_private_key_is_rejected_without_panicking() -> anyhow::Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("store");
    let mut identity = identity::generate("malformed");
    identity.privkey_hex = Some("1234".into());
    let result = catch_unwind(|| OlmStore::open(&path, &identity, "gateway"));
    assert!(result.is_ok_and(|result| result.is_err()));
    assert!(!path.exists());
    Ok(())
}
