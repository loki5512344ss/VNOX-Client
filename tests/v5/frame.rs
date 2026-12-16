use std::time::Duration;

use tokio::io::AsyncWriteExt;
use vnox_client::proto::framing;
use vnox_client::proto::v5::frame::{FrameError, MAX_FRAME_LEN, encode_frame, parse_frame_len};

#[test]
fn four_mebibyte_boundary_is_accepted() {
    assert_eq!(MAX_FRAME_LEN, 4_194_304);
    assert_eq!(parse_frame_len(4_194_304u32.to_be_bytes()), Ok(4_194_304));
    let body = vec![0u8; MAX_FRAME_LEN as usize];
    let framed = encode_frame(&body).unwrap();
    assert_eq!(&framed[..4], &4_194_304u32.to_be_bytes());
    assert_eq!(framed.len(), 4 + MAX_FRAME_LEN as usize);
}

#[test]
fn over_limit_length_is_rejected_before_body() {
    assert_eq!(
        parse_frame_len(4_194_305u32.to_be_bytes()),
        Err(FrameError::TooLarge(4_194_305))
    );
    let mut body = vec![0u8; MAX_FRAME_LEN as usize + 1];
    assert_eq!(encode_frame(&body), Err(FrameError::TooLarge(4_194_305)));
    body.clear();
}

#[test]
fn zero_length_is_rejected() {
    assert_eq!(parse_frame_len(0u32.to_be_bytes()), Err(FrameError::Empty));
    assert_eq!(encode_frame(&[]), Err(FrameError::Empty));
}

#[tokio::test]
async fn reader_rejects_over_limit_without_reading_body() {
    let (mut client, mut peer) = tokio::io::duplex(64);
    peer.write_all(&4_194_305u32.to_be_bytes()).await.unwrap();
    let result = tokio::time::timeout(Duration::from_millis(200), framing::read(&mut client))
        .await
        .expect("length must be rejected before any body byte arrives");
    assert!(result.is_err());
}

#[tokio::test]
async fn reader_rejects_zero_length_without_reading_body() {
    let (mut client, mut peer) = tokio::io::duplex(64);
    peer.write_all(&0u32.to_be_bytes()).await.unwrap();
    let result = tokio::time::timeout(Duration::from_millis(200), framing::read(&mut client))
        .await
        .expect("zero length must be rejected without waiting for a body");
    assert!(result.is_err());
}

#[tokio::test]
async fn reader_accepts_boundary_prefix_and_waits_for_body() {
    let (mut client, mut peer) = tokio::io::duplex(64);
    peer.write_all(&4_194_304u32.to_be_bytes()).await.unwrap();
    let result = tokio::time::timeout(Duration::from_millis(30), framing::read(&mut client)).await;
    assert!(
        result.is_err(),
        "the valid prefix was accepted and the body is pending"
    );
}
