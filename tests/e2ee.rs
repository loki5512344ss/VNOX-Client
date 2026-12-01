use std::panic::catch_unwind;

use vnox_client::{e2ee, identity::Identity};
use x25519_dalek::StaticSecret;

#[test]
fn keypair_derivation_handles_missing_signing_key_without_panicking() {
    let identity = Identity {
        nickname: "incomplete".into(),
        pubkey_hex: String::new(),
        privkey_hex: None,
    };

    let result = catch_unwind(|| e2ee::derive_e2ee_keypair(&identity));
    assert!(result.is_ok());
    assert!(result.is_ok_and(|result| result.is_err()));
}

#[test]
fn shared_secret_derivation_handles_invalid_peer_key_length_without_panicking() {
    let secret = StaticSecret::from([7; 32]);

    let result = catch_unwind(|| e2ee::compute_shared_secret(&secret, &[1, 2, 3]));
    assert!(result.is_ok());
    assert!(result.is_ok_and(|result| result.is_err()));
}

#[test]
fn decryption_handles_unauthenticated_ciphertext_without_panicking() {
    let key = [9; 32];

    let result = catch_unwind(|| e2ee::decrypt_message(&key, "message", b"invalid"));
    assert!(result.is_ok());
    assert!(result.is_ok_and(|result| result.is_err()));
}

#[test]
fn e2ee_roundtrip_preserves_plaintext() -> anyhow::Result<()> {
    let key = [9; 32];
    let ciphertext = e2ee::encrypt_message(&key, "message", "hello")?;

    assert_eq!(
        e2ee::decrypt_message(&key, "message", &ciphertext)?,
        "hello"
    );
    Ok(())
}
