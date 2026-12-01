use ed25519_dalek::{Signer, SigningKey};

/// Deterministic key used only by tests.
pub fn signing_key() -> SigningKey {
    SigningKey::from_bytes(&[7u8; 32])
}

pub fn public() -> [u8; 32] {
    signing_key().verifying_key().to_bytes()
}

pub fn sign(message: &[u8]) -> Vec<u8> {
    signing_key().sign(message).to_bytes().to_vec()
}
