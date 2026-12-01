use super::{ChaCha20Poly1305, Credentials, Payload, ReplayWindow, VoiceFrame, encode, nonce};

fn credentials() -> Credentials {
    Credentials {
        route_id: [1; 16],
        c2s_key: [2; 32],
        s2c_key: [3; 32],
        channel_id: "voice".into(),
    }
}
#[test]
fn replay_window_allows_reordering_but_never_duplicates_or_wrap() {
    let mut window = ReplayWindow::default();
    for value in [3, 1, 2, 5, 4] {
        assert!(window.accept(value));
    }
    for value in [1, 2, 3, 4, 5] {
        assert!(!window.accept(value));
    }
    assert!(window.accept(200));
    assert!(!window.accept(0));
    assert!(window.accept(u64::MAX));
    assert!(!window.accept(0));
}
#[test]
fn c2s_datagram_has_explicit_authenticated_sequence_and_no_claimed_sender() {
    let credentials = credentials();
    let data = encode(&credentials, 42, 7, 48000, b"opus").unwrap();
    let nonce = nonce(42);
    let cipher = ChaCha20Poly1305::new((&credentials.c2s_key).into());
    let plain = cipher
        .decrypt(
            (&nonce).into(),
            Payload {
                msg: &data[28..],
                aad: &data[..28],
            },
        )
        .unwrap();
    let frame = VoiceFrame::decode(plain.as_slice()).unwrap();
    assert!(frame.sender_user_id.is_empty());
    assert!(frame.sender_session_id.is_empty());
    assert_eq!(frame.opus, b"opus");
    let mut tampered = data.clone();
    tampered[27] ^= 1;
    assert!(
        cipher
            .decrypt(
                (&nonce).into(),
                Payload {
                    msg: &tampered[28..],
                    aad: &tampered[..28]
                }
            )
            .is_err()
    );
}
#[test]
fn nonce_exhaustion_and_oversized_opus_fail_closed() {
    assert!(encode(&credentials(), u64::MAX, 0, 0, b"").is_err());
    assert!(encode(&credentials(), 0, 0, 0, &vec![0; 2000]).is_err());
}
use chacha20poly1305::{KeyInit, aead::Aead};
use prost::Message;
