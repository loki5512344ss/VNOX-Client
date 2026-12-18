use prost::Message;
use vnox_client::proto::framing;
use vnox_client::proto::v5::{
    ClientFrame, MediaEvent, Pong, ServerFrame, client_frame, server_frame,
};

#[tokio::test]
async fn client_requests_use_nonzero_unique_request_ids() {
    let (mut client, mut peer) = tokio::io::duplex(4096);
    let mut seq = 0u32;
    for timestamp in [11i64, 22] {
        let request_id = framing::next_request_id(&mut seq).unwrap();
        framing::send_client_frame(
            &mut client,
            &ClientFrame {
                request_id,
                body: Some(client_frame::Body::Ping(vnox_client::proto::v5::Ping {
                    timestamp,
                })),
            },
        )
        .await
        .unwrap();
    }
    assert_eq!(seq, 2);
    let mut ids = Vec::new();
    for timestamp in [11i64, 22] {
        let body = framing::read_frame(&mut peer).await.unwrap();
        let frame = ClientFrame::decode(body.as_slice()).unwrap();
        assert_ne!(frame.request_id, 0);
        ids.push(frame.request_id);
        let Some(client_frame::Body::Ping(ping)) = frame.body else {
            panic!("expected Ping");
        };
        assert_eq!(ping.timestamp, timestamp);
    }
    assert_eq!(ids, vec![1, 2]);
}

#[tokio::test]
async fn server_frames_expose_echoed_request_id_and_push_zero() {
    let (mut server, mut client) = tokio::io::duplex(4096);
    framing::send_server_frame(
        &mut server,
        &ServerFrame {
            request_id: 42,
            body: Some(server_frame::Body::Pong(Pong { timestamp: 1234 })),
        },
    )
    .await
    .unwrap();
    let packet = framing::read(&mut client).await.unwrap();
    assert_eq!(packet.request_id, 42);
    assert!(matches!(packet.typed, Some(server_frame::Body::Pong(_))));
    let event = MediaEvent {
        action: 1,
        channel_id: "voice".into(),
        ..Default::default()
    };
    framing::send_server_frame(
        &mut server,
        &ServerFrame {
            request_id: 0,
            body: Some(server_frame::Body::MediaEvent(event.clone())),
        },
    )
    .await
    .unwrap();
    let push = framing::read(&mut client).await.unwrap();
    assert_eq!(push.request_id, 0);
    assert_eq!(push.typed, Some(server_frame::Body::MediaEvent(event)));
}

#[tokio::test]
async fn pong_body_preserves_timestamp() {
    let (mut server, mut client) = tokio::io::duplex(4096);
    framing::send_server_frame(
        &mut server,
        &ServerFrame {
            request_id: 9,
            body: Some(server_frame::Body::Pong(Pong { timestamp: 1234 })),
        },
    )
    .await
    .unwrap();
    let packet = framing::read(&mut client).await.unwrap();
    assert_eq!(packet.request_id, 9);
    assert!(matches!(
        packet.typed,
        Some(server_frame::Body::Pong(Pong { timestamp: 1234 }))
    ));
}
