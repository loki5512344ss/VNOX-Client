use chacha20poly1305::{
    ChaCha20Poly1305, Key, KeyInit, Nonce,
    aead::{Aead, Payload},
};

fn make_nonce(cid: &[u8; 8], seq: u64) -> [u8; 12] {
    let mut nonce = [0u8; 12];
    nonce[..8].copy_from_slice(cid);
    nonce[8..12].copy_from_slice(&(seq as u32).to_le_bytes());
    nonce
}

#[cfg(test)]
pub fn encrypt_with_key(key: &[u8; 32], cid: &[u8; 8], seq: u64, plaintext: &[u8]) -> Vec<u8> {
    encrypt_with_aad(key, cid, seq, plaintext, &[])
}

pub fn encrypt_with_aad(
    key: &[u8; 32],
    cid: &[u8; 8],
    seq: u64,
    plaintext: &[u8],
    aad: &[u8],
) -> Vec<u8> {
    let cipher = ChaCha20Poly1305::new(&Key::from(*key));
    let nonce_bytes = make_nonce(cid, seq);
    let nonce = Nonce::from(nonce_bytes);
    cipher
        .encrypt(
            &nonce,
            Payload {
                msg: plaintext,
                aad,
            },
        )
        .expect("ChaCha20-Poly1305 encryption infallible")
}

#[cfg(test)]
pub fn decrypt_with_key(
    key: &[u8; 32],
    cid: &[u8; 8],
    seq: u64,
    ciphertext: &[u8],
) -> anyhow::Result<Vec<u8>> {
    decrypt_with_aad(key, cid, seq, ciphertext, &[])
}

pub fn decrypt_with_aad(
    key: &[u8; 32],
    cid: &[u8; 8],
    seq: u64,
    ciphertext: &[u8],
    aad: &[u8],
) -> anyhow::Result<Vec<u8>> {
    let cipher = ChaCha20Poly1305::new(&Key::from(*key));
    let nonce_bytes = make_nonce(cid, seq);
    let nonce = Nonce::from(nonce_bytes);
    cipher
        .decrypt(
            &nonce,
            Payload {
                msg: ciphertext,
                aad,
            },
        )
        .map_err(|e| anyhow::anyhow!("decryption failed: {e:?}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ciphertext_matches_existing_lnex_wire_format() {
        let key = core::array::from_fn(|index| index as u8);
        let cid = [7, 0, 0, 0, 0x40, 0x41, 0x42, 0x43];
        // Independently checked with Python cryptography and shared with gateway.
        let expected = hex::decode(
            "1fa23e7a312509b0fc8729521811348ff880daa5598c43a57635975f81278abdf4461b25af86aee1c3",
        )
        .unwrap();
        let ciphertext = encrypt_with_key(&key, &cid, 0x47464544, b"VNOX dependency migration");
        assert_eq!(ciphertext, expected);
        assert_eq!(
            decrypt_with_key(&key, &cid, 0x47464544, &expected).unwrap(),
            b"VNOX dependency migration",
        );
    }
}
