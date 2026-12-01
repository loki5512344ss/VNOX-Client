use super::{Reader};

use tokio::io::AsyncWriteExt;
use tokio::time::{Duration, timeout};

fn server_frame(pid: u16, seq: u32, payload: &[u8]) -> Vec<u8> {
    let mut seq = seq;
    super::super::encode_frame(pid, &mut seq, payload)
}

#[tokio::test]
async fn cancelling_wait_retains_partial_control_frame() {
    let (reader, mut writer) = tokio::io::duplex(256);
    let mut reader = Reader::new(reader);
    let frame = server_frame(5, 2, b"protobuf");
    writer.write_all(&frame[..5]).await.unwrap();
    assert!(
        timeout(Duration::from_millis(5), reader.next())
            .await
            .is_err()
    );
    writer.write_all(&frame[5..]).await.unwrap();
    let packet = timeout(Duration::from_secs(1), reader.next())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(packet.payload, b"protobuf");
}
#[tokio::test]
async fn replayed_control_sequence_is_rejected() {
    let (reader, mut writer) = tokio::io::duplex(256);
    let mut reader = Reader::new(reader);
    let frame = server_frame(5, 2, b"");
    writer.write_all(&frame).await.unwrap();
    reader.next().await.unwrap();
    writer.write_all(&frame).await.unwrap();
    assert!(reader.next().await.is_err());
}
#[tokio::test]
async fn legacy_encrypted_flag_is_rejected() {
    let (reader, mut writer) = tokio::io::duplex(256);
    let mut reader = Reader::new(reader);
    let mut frame = server_frame(5, 2, b"0123456789abcdef");
    frame[2..4].copy_from_slice(&2u16.to_be_bytes());
    writer.write_all(&frame).await.unwrap();
    assert!(reader.next().await.is_err());
}
