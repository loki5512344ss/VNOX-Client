use super::{RELEASE_PUBLIC_KEY, UpdateError, is_placeholder, verify, verify_any};

use super::test_keys::*;
use crate::util::encoding::hex;

#[test]
fn valid_signature_verifies() {
    let msg = b"{\"version\":\"1.0.0\"}";
    verify(&public(), msg, &sign(msg)).unwrap();
}

#[test]
fn hex_signature_is_accepted() {
    let msg = b"manifest";
    let text = format!("{}\n", hex::encode(&sign(msg)));
    verify(&public(), msg, text.as_bytes()).unwrap();
}

#[test]
fn tampered_message_fails() {
    let sig = sign(b"manifest");
    assert!(matches!(
        verify(&public(), b"manifesT", &sig),
        Err(UpdateError::BadSignature)
    ));
}

#[test]
fn bad_signature_fails() {
    let mut sig = sign(b"manifest");
    sig[3] ^= 1;
    assert!(verify(&public(), b"manifest", &sig).is_err());
    assert!(verify(&public(), b"manifest", b"short").is_err());
}

#[test]
fn wrong_key_fails() {
    let other = ed25519_dalek::SigningKey::from_bytes(&[9u8; 32]);
    let key = other.verifying_key().to_bytes();
    assert!(verify(&key, b"manifest", &sign(b"manifest")).is_err());
}

#[test]
fn base64_signature_from_the_ci_is_accepted() {
    let msg = b"manifest";
    // Captured from STANDARD encoding of sign(b"manifest") before dependency removal.
    let text = "QgLS5ubIWXm582QVY7VrY0KbkW7cTzncq/1DnFU5jxCGj3EaG+slG9Mv48kxDFaiqffCjEYmBNGAtWM6MeYeCA==\n";
    verify(&public(), msg, text.as_bytes()).unwrap();
}

#[test]
fn either_rotation_key_may_sign() {
    let old = ed25519_dalek::SigningKey::from_bytes(&[9u8; 32])
        .verifying_key()
        .to_bytes();
    let msg = b"manifest";
    verify_any(&[old, public()], msg, &sign(msg)).unwrap();
    assert!(verify_any(&[old], msg, &sign(msg)).is_err());
    assert!(matches!(
        verify_any(&[[0u8; 32]], msg, &sign(msg)),
        Err(UpdateError::NoReleaseKey)
    ));
}

#[test]
fn placeholder_key_never_verifies() {
    assert!(is_placeholder(&[0u8; 32]));
    assert!(!is_placeholder(&RELEASE_PUBLIC_KEY));
    assert!(matches!(
        verify(&[0u8; 32], b"m", &sign(b"m")),
        Err(UpdateError::NoReleaseKey)
    ));
}
