use super::{decode_frame, encode_frame};
use crate::proto::payloads::PID_PING;
use crate::proto::v5::frame::{MAX_FRAME_LEN, parse_frame_len};

#[test]
fn encode_decode_roundtrip() {
    let payload = br#"{"ping":true}"#;
    let mut seq = 7u32;
    let frame = encode_frame(PID_PING, &mut seq, payload).unwrap();
    assert_eq!(seq, 8, "request_id counter starts at one and increments");
    let pkt = decode_frame(&frame).unwrap();
    assert_eq!(pkt.packet_id, PID_PING);
    assert_eq!(pkt.request_id, 8);
    assert_eq!(pkt.payload, payload);
}

#[test]
fn decode_rejects_oversized_length_before_body() {
    let prefix = 4_194_305u32.to_be_bytes();
    assert!(decode_frame(&prefix).is_err());
}

#[test]
fn decode_rejects_zero_length() {
    assert!(decode_frame(&0u32.to_be_bytes()).is_err());
}

#[test]
fn decode_rejects_truncated_body() {
    let mut seq = 0u32;
    let frame = encode_frame(PID_PING, &mut seq, b"x").unwrap();
    let truncated = &frame[..frame.len() - 1];
    assert!(decode_frame(truncated).is_err());
}

#[test]
fn decode_rejects_short_prefix() {
    assert!(decode_frame(&[0u8; 3]).is_err());
}

#[test]
fn boundary_length_is_accepted_and_one_byte_more_is_rejected() {
    assert_eq!(
        parse_frame_len(MAX_FRAME_LEN.to_be_bytes()),
        Ok(MAX_FRAME_LEN as usize)
    );
    let mut seq = 0u32;
    let oversized = vec![0u8; MAX_FRAME_LEN as usize + 1];
    assert!(encode_frame(PID_PING, &mut seq, &oversized).is_err());
}
