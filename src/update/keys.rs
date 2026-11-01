//! Release signing key and detached signature verification.
//!
//! The manifest is signed with Ed25519 over its exact bytes. The signature is verified before the
//! manifest is parsed, so a forged or tampered document never reaches the JSON parser.

use ed25519_dalek::{Signature, VerifyingKey};

use super::UpdateError;

/// Public half of the release signing key, embedded in the binary.
///
/// The matching secret key lives only in the CI secret `VNOX_RELEASE_SIGNING_KEY`
/// (`manifest.json.sig` is produced from it). An all-zero value is treated as an unconfigured
/// placeholder and the updater refuses to run ([`is_placeholder`]). Rotating the key requires
/// shipping a release signed with the old key that embeds the new one.
pub const RELEASE_PUBLIC_KEY: [u8; 32] = [
    0x7e, 0xd5, 0x38, 0x8c, 0xff, 0x33, 0xa2, 0xaf, 0x13, 0x52, 0xc2, 0x67, 0xef, 0x84, 0x2f, 0xe0,
    0xac, 0x37, 0x13, 0x42, 0xb7, 0x6b, 0xba, 0x4c, 0x0b, 0x7c, 0x41, 0xaf, 0x11, 0x4c, 0x95, 0x4c,
];

/// Second public key accepted during a key rotation, `None` otherwise. A release that embeds both
/// keys is signed with the old one; the next releases are signed with the new one.
pub const RELEASE_PUBLIC_KEY_NEXT: Option<[u8; 32]> = None;

/// The keys a production build accepts.
pub fn production_keys() -> Vec<[u8; 32]> {
    std::iter::once(RELEASE_PUBLIC_KEY)
        .chain(RELEASE_PUBLIC_KEY_NEXT)
        .collect()
}

/// True when `key` is the unconfigured placeholder.
pub fn is_placeholder(key: &[u8; 32]) -> bool {
    key.iter().all(|byte| *byte == 0)
}

/// Decodes a detached signature. The release CI writes base64 text; raw 64 bytes and 128
/// character hex text are accepted too.
pub fn decode_signature(bytes: &[u8]) -> Result<Signature, UpdateError> {
    let raw: [u8; 64] = if bytes.len() == 64 {
        bytes.try_into().map_err(|_| UpdateError::BadSignature)?
    } else {
        let text = std::str::from_utf8(bytes)
            .map_err(|_| UpdateError::BadSignature)?
            .trim();
        let decoded = base64::Engine::decode(&base64::engine::general_purpose::STANDARD, text)
            .ok()
            .filter(|decoded| decoded.len() == 64)
            .or_else(|| hex::decode(text).ok())
            .ok_or(UpdateError::BadSignature)?;
        decoded.try_into().map_err(|_| UpdateError::BadSignature)?
    };
    Ok(Signature::from_bytes(&raw))
}

/// Verifies against any of `keys` (placeholders are skipped). With no usable key, updates are off.
pub fn verify_any(keys: &[[u8; 32]], message: &[u8], signature: &[u8]) -> Result<(), UpdateError> {
    let usable: Vec<&[u8; 32]> = keys.iter().filter(|k| !is_placeholder(k)).collect();
    if usable.is_empty() {
        return Err(UpdateError::NoReleaseKey);
    }
    let mut last = UpdateError::BadSignature;
    for key in usable {
        match verify(key, message, signature) {
            Ok(()) => return Ok(()),
            Err(error) => last = error,
        }
    }
    Err(last)
}

/// Verifies `signature` over exactly `message` with the strict Ed25519 rules.
pub fn verify(key: &[u8; 32], message: &[u8], signature: &[u8]) -> Result<(), UpdateError> {
    if is_placeholder(key) {
        return Err(UpdateError::NoReleaseKey);
    }
    let key = VerifyingKey::from_bytes(key).map_err(|_| UpdateError::NoReleaseKey)?;
    let signature = decode_signature(signature)?;
    key.verify_strict(message, &signature)
        .map_err(|_| UpdateError::BadSignature)
}

#[cfg(test)]
pub(crate) mod test_keys {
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
}

#[cfg(test)]
mod tests {
    use super::test_keys::*;
    use super::*;

    #[test]
    fn valid_signature_verifies() {
        let msg = b"{\"version\":\"1.0.0\"}";
        verify(&public(), msg, &sign(msg)).unwrap();
    }

    #[test]
    fn hex_signature_is_accepted() {
        let msg = b"manifest";
        let text = format!("{}\n", hex::encode(sign(msg)));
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
        let text = format!(
            "{}\n",
            base64::Engine::encode(&base64::engine::general_purpose::STANDARD, sign(msg))
        );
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
}
