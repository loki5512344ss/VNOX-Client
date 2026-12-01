use anyhow::{Context, Result, anyhow};
use chacha20poly1305::aead::Aead;
use chacha20poly1305::{ChaCha20Poly1305, KeyInit, Nonce};
use hkdf::Hkdf;
use sha2::{Digest, Sha256, Sha512};
use x25519_dalek::{PublicKey, StaticSecret};

use crate::identity::Identity;

pub fn derive_e2ee_keypair(identity: &Identity) -> Result<(StaticSecret, PublicKey)> {
    let sk = identity
        .signing_key()
        .ok_or_else(|| anyhow!("identity has no valid signing key"))?;
    let hash = Sha512::digest(sk.to_bytes());
    let mut e2ee_seed = [0u8; 32];
    e2ee_seed.copy_from_slice(&hash[..32]);
    let static_secret = StaticSecret::from(e2ee_seed);
    let public = PublicKey::from(&static_secret);
    Ok((static_secret, public))
}

pub fn compute_shared_secret(
    my_secret: &StaticSecret,
    peer_public_bytes: &[u8],
) -> Result<[u8; 32]> {
    let peer_pk: [u8; 32] = peer_public_bytes
        .try_into()
        .map_err(|_| anyhow!("peer public key must contain exactly 32 bytes"))?;
    let peer_public = PublicKey::from(peer_pk);
    let shared = my_secret.diffie_hellman(&peer_public);
    let hk = Hkdf::<Sha256>::new(Some(b"VNOX-E2EE-v1"), shared.as_bytes());
    let mut msg_key = [0u8; 32];
    hk.expand(b"dm-key", &mut msg_key)
        .context("could not derive E2EE message key")?;
    Ok(msg_key)
}

pub fn encrypt_message(msg_key: &[u8; 32], message_id: &str, plaintext: &str) -> Result<Vec<u8>> {
    let cipher = ChaCha20Poly1305::new_from_slice(msg_key)
        .map_err(|_| anyhow!("invalid E2EE message key"))?;
    let nonce = message_nonce(message_id)?;
    cipher
        .encrypt(&nonce, plaintext.as_bytes())
        .map_err(|_| anyhow!("could not encrypt E2EE message"))
}

pub fn decrypt_message(msg_key: &[u8; 32], message_id: &str, ciphertext: &[u8]) -> Result<String> {
    let cipher = ChaCha20Poly1305::new_from_slice(msg_key)
        .map_err(|_| anyhow!("invalid E2EE message key"))?;
    let nonce = message_nonce(message_id)?;
    let plaintext = cipher
        .decrypt(&nonce, ciphertext)
        .map_err(|_| anyhow!("could not authenticate or decrypt E2EE message"))?;
    String::from_utf8(plaintext).context("decrypted E2EE message is not UTF-8")
}

fn message_nonce(message_id: &str) -> Result<Nonce> {
    let hash = Sha256::digest(message_id.as_bytes());
    let bytes: [u8; 12] = hash[..12]
        .try_into()
        .map_err(|_| anyhow!("message nonce digest has an invalid length"))?;
    Ok(Nonce::from(bytes))
}
