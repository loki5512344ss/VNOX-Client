use super::{HDR_SIZE, MAX_PAYLOAD, decode_frame, encode_frame};

use crate::proto::payloads::PID_PING;

#[test]
fn encode_decode_roundtrip() {
    let payload = br#"{"ping":true}"#;
    let mut seq = 7u32;
    let frame = encode_frame(PID_PING, &mut seq, payload);
    assert_eq!(seq, 8);
    let pkt = decode_frame(&frame).unwrap();
    assert_eq!(pkt.packet_id, PID_PING);
    assert_eq!(pkt.payload, payload);
}

#[test]
fn decode_rejects_oversized_length() {
    let mut hdr = [0u8; HDR_SIZE];
    hdr[0..2].copy_from_slice(&PID_PING.to_be_bytes());
    hdr[8..12].copy_from_slice(&(MAX_PAYLOAD + 1).to_be_bytes());
    assert!(decode_frame(&hdr).is_err());
}

#[test]
fn decode_rejects_truncated_body() {
    let mut seq = 0u32;
    let frame = encode_frame(PID_PING, &mut seq, b"x");
    let truncated = &frame[..frame.len() - 1];
    assert!(decode_frame(truncated).is_err());
}

#[test]
fn decode_rejects_short_header() {
    let bytes = [0u8; HDR_SIZE - 1];

    assert!(decode_frame(&bytes).is_err());
}
