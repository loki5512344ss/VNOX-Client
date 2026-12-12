use super::{Manifest, UpdateError, Version};

use super::super::keys::test_keys::{public, sign};
use super::test_support::sample;

#[test]
fn signed_manifest_parses() {
    let bytes = serde_json::to_vec(&sample(
        "0.2.0",
        "https://github.com/loki5512344ss/VNOX-Client/releases/download/v0.2.0/x",
        "ab",
        1,
    ))
    .unwrap();
    let manifest = Manifest::verify_and_parse(&[public()], &bytes, &sign(&bytes)).unwrap();
    assert_eq!(manifest.version().unwrap(), Version::new(0, 2, 0));
}

#[test]
fn tampered_manifest_is_rejected_before_parsing() {
    let mut bytes = serde_json::to_vec(&sample(
        "0.2.0",
        "https://github.com/loki5512344ss/VNOX-Client/releases/download/v0.2.0/x",
        "ab",
        1,
    ))
    .unwrap();
    let sig = sign(&bytes);
    bytes[2] ^= 0x20;
    assert!(matches!(
        Manifest::verify_and_parse(&[public()], &bytes, &sig),
        Err(UpdateError::BadSignature)
    ));
}

#[test]
fn signed_garbage_is_a_manifest_error() {
    let bytes = b"not json";
    assert!(matches!(
        Manifest::verify_and_parse(&[public()], bytes, &sign(bytes)),
        Err(UpdateError::Manifest(_))
    ));
}
