use prost::Message;
use vnox_client::proto::framing;
use vnox_client::proto::payloads::{PID_PING, PID_PONG};
use vnox_client::proto::v5::{ClientFrame, LegacyPacket, ServerFrame, client_frame, server_frame};

#[tokio::test]
async fn client_requests_use_nonzero_unique_request_ids() {
    let (mut client, mut peer) = tokio::io::duplex(4096);
    let mut seq = 0u32;
    framing::write(&mut client, PID_PING, &mut seq, b"first")
        .await
        .unwrap();
    framing::write(&mut client, PID_PING, &mut seq, b"second")
        .await
        .unwrap();
    assert_eq!(seq, 2);
    let mut ids = Vec::new();
    for expected_payload in [b"first".as_slice(), b"second".as_slice()] {
        let body = framing::read_frame(&mut peer).await.unwrap();
        let frame = ClientFrame::decode(body.as_slice()).unwrap();
        assert_ne!(frame.request_id, 0);
        ids.push(frame.request_id);
        let Some(client_frame::Body::Legacy(legacy)) = frame.body else {
            panic!("expected LegacyPacket");
        };
        assert_eq!(legacy.packet_id, u32::from(PID_PING));
        assert_eq!(legacy.payload, expected_payload);
    }
    assert_eq!(ids, vec![1, 2]);
}

#[tokio::test]
async fn server_frames_expose_echoed_request_id_and_push_zero() {
    let (mut server, mut client) = tokio::io::duplex(4096);
    for request_id in [0u64, 42] {
        let frame = ServerFrame {
            request_id,
            body: Some(server_frame::Body::Legacy(LegacyPacket {
                packet_id: u32::from(PID_PING),
                payload: format!("payload-{request_id}").into_bytes(),
            })),
        };
        framing::send_server_frame(&mut server, &frame)
            .await
            .unwrap();
        let packet = framing::read(&mut client).await.unwrap();
        assert_eq!(packet.request_id, request_id);
        assert_eq!(packet.packet_id, PID_PING);
        assert_eq!(packet.payload, format!("payload-{request_id}").into_bytes());
    }
}

#[tokio::test]
async fn pong_body_delivers_legacy_pong_payload() {
    let (mut server, mut client) = tokio::io::duplex(4096);
    framing::send_server_frame(
        &mut server,
        &ServerFrame {
            request_id: 9,
            body: Some(server_frame::Body::Pong(vnox_client::proto::v5::Pong {
                timestamp: 1234,
            })),
        },
    )
    .await
    .unwrap();
    let packet = framing::read(&mut client).await.unwrap();
    assert_eq!(packet.packet_id, PID_PONG);
    assert_eq!(packet.request_id, 9);
    let pong: vnox_client::proto::wire::Pong =
        vnox_client::proto::wire::decode(&packet.payload).unwrap();
    assert_eq!(pong.timestamp, 1234);
}
