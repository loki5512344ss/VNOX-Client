use super::Reader;

use tokio::io::AsyncWriteExt;
use tokio::time::{Duration, timeout};

fn server_frame(pid: u16, seq: u32, payload: &[u8]) -> Vec<u8> {
    let mut seq = seq;
    super::super::encode_frame(pid, &mut seq, payload).unwrap()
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
async fn oversized_length_is_rejected_before_body() {
    let (reader, mut writer) = tokio::io::duplex(256);
    let mut reader = Reader::new(reader);
    writer.write_all(&4_194_305u32.to_be_bytes()).await.unwrap();
    let result = timeout(Duration::from_millis(100), reader.next())
        .await
        .expect("must reject from the length prefix without waiting for a body");
    assert!(result.is_err());
}
#[tokio::test]
async fn zero_length_frame_is_rejected() {
    let (reader, mut writer) = tokio::io::duplex(256);
    let mut reader = Reader::new(reader);
    writer.write_all(&0u32.to_be_bytes()).await.unwrap();
    let result = timeout(Duration::from_millis(100), reader.next())
        .await
        .expect("must reject zero length without waiting for a body");
    assert!(result.is_err());
}
