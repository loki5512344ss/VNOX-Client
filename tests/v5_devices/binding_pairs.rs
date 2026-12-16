use super::support::{Harness, device_id, proof_for};
use vnox_client::net::invite;
use vnox_client::proto::devices;
use vnox_client::proto::framing;
use vnox_client::proto::types::{NetCommand, NetEvent};
use vnox_client::proto::v5::{self, client_frame, server_frame};

#[tokio::test]
async fn bind_invite_pair_roundtrips_typed_body_and_request_id() {
    let identity = vnox_client::crypto::identity::generate("bind-pair");
    let proof = proof_for(&identity);
    let account_id = uuid::Uuid::new_v4().to_string();
    let (mut client, mut server) = tokio::io::duplex(4096);
    let server_identity = identity.clone();
    let server_account = account_id.clone();
    let server_proof = proof.clone();
    let server_task = tokio::spawn(async move {
        let frame = framing::read_client_frame(&mut server).await.unwrap();
        assert_ne!(frame.request_id, 0);
        let Some(client_frame::Body::BindInvite(request)) = frame.body else {
            panic!("expected BindInvite body");
        };
        assert_eq!(request.code, "0123456789abcdef".repeat(2));
        assert_eq!(
            request.device_public_key,
            server_identity.verifying_key().unwrap().to_bytes().to_vec()
        );
        framing::send_server_frame(
            &mut server,
            &v5::ServerFrame {
                request_id: frame.request_id,
                body: Some(server_frame::Body::BindInviteResult(v5::BindInviteResult {
                    account_id: server_account,
                    account_proof: server_proof,
                })),
            },
        )
        .await
        .unwrap();
    });
    let mut seq = 0;
    let outcome = invite::bind(
        &mut client,
        &identity,
        &"0123456789abcdef".repeat(2),
        &mut seq,
    )
    .await
    .unwrap();
    server_task.await.unwrap();
    assert_eq!(outcome.account_id, account_id);
    assert_eq!(outcome.account_proof, proof);
    assert_eq!(seq, 1);
}

#[tokio::test]
async fn get_media_session_pair_roundtrips_typed_body_and_request_id() {
    let mut h = Harness::new();
    let frame = h
        .send(&NetCommand::GetMediaSession {
            channel_id: "voice-1".into(),
        })
        .await;
    assert_ne!(frame.request_id, 0);
    let Some(client_frame::Body::GetMediaSession(request)) = frame.body else {
        panic!("expected GetMediaSession body");
    };
    assert_eq!(request.channel_id, "voice-1");
    let session = v5::MediaSession {
        channel_id: "voice-1".into(),
        url: "wss://voice.example:7880".into(),
        token: "header.payload.signature".into(),
        room: "voice-voice-1".into(),
        participant_identity: device_id(),
        expires_at: 1_700_000_000,
        generation: 2,
    };
    let event = h
        .respond(
            frame.request_id,
            server_frame::Body::MediaSession(session.clone()),
        )
        .await;
    let NetEvent::MediaSessionResult(Ok(result)) = event else {
        panic!("expected MediaSession result, got {event:?}");
    };
    assert_eq!(result, session);
    assert_eq!(devices::new_request_id().len(), 36);
}
