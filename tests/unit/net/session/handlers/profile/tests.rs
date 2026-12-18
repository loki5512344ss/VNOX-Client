use super::{
    Duration, Instant, NetCommand, PID_ATTACHMENT_UPLOAD, PID_PROFILE_UPDATE, RefreshTask,
    VecDeque, actions, cancel, cancel_channel, due, enqueue, framing, send, wire,
};
use crate::net::dm::devices::Negotiated;
use crate::net::typed::State;
use crate::proto::v5::{ClientFrame, client_frame};
use tokio::sync::mpsc;

fn legacy_id(frame: &ClientFrame) -> Option<u16> {
    match frame.body.as_ref()? {
        client_frame::Body::Legacy(packet) => Some(packet.packet_id as u16),
        _ => None,
    }
}

#[tokio::test]
async fn legacy_session_without_live_profiles_sends_chat_voice_and_image_without_profile_packet() {
    let legacy: wire::Session = wire::decode(&[10, 1, b's', 18, 1, b't']).unwrap();
    assert!(!legacy.live_profiles);
    assert!(
        !due(legacy.live_profiles, None),
        "legacy actions never wait for profile HTTP"
    );
    let (mut stream, mut peer) = tokio::io::duplex(65536);
    let (tx, _rx) = mpsc::channel(8);
    let mut seq = 2;
    let mut sent = None;
    send(
        legacy.live_profiles,
        &mut stream,
        &mut seq,
        b"not supported".to_vec(),
        &mut sent,
    )
    .await
    .unwrap();
    assert!(sent.is_none());
    let mut pending = VecDeque::from([
        NetCommand::SendChat {
            channel_id: "general".into(),
            content: "legacy message".into(),
            reply_to: None,
        },
        NetCommand::JoinChannel {
            channel_id: "voice".into(),
        },
        NetCommand::AttachmentUpload {
            request_id: "image".into(),
            channel_id: "general".into(),
            data: vec![1, 2, 3],
        },
    ]);
    let mut typed = State::new();
    actions(
        &mut stream,
        &mut seq,
        &mut vec!["general".into()],
        &mut pending,
        &mut typed,
        Negotiated::all(),
        &tx,
    )
    .await
    .unwrap();
    let chat = framing::read_client_frame(&mut peer).await.unwrap();
    assert_ne!(chat.request_id, 0);
    assert!(matches!(
        chat.body,
        Some(client_frame::Body::SendChatMessage(_))
    ));
    let join = framing::read_client_frame(&mut peer).await.unwrap();
    assert!(join.request_id > chat.request_id);
    assert!(matches!(
        join.body,
        Some(client_frame::Body::JoinChannel(_))
    ));
    let image = framing::read_client_frame(&mut peer).await.unwrap();
    assert_eq!(legacy_id(&image), Some(PID_ATTACHMENT_UPLOAD));
}
#[test]
fn image_actions_share_bounded_byte_budget_and_leave_cancels_upload() {
    let mut pending = VecDeque::new();
    assert!(enqueue(
        &mut pending,
        NetCommand::AttachmentUpload {
            request_id: "one".into(),
            channel_id: "general".into(),
            data: vec![0; 3 * 1024 * 1024]
        }
    ));
    assert!(!enqueue(
        &mut pending,
        NetCommand::AttachmentUpload {
            request_id: "two".into(),
            channel_id: "general".into(),
            data: vec![0; 3 * 1024 * 1024]
        }
    ));
    assert_eq!(pending.len(), 1);
    cancel_channel(&mut pending, "general");
    assert!(pending.is_empty());
}
#[tokio::test]
async fn disconnect_switch_and_session_drop_cancel_refresh_and_never_replay_pending_actions() {
    for session_end in [false, true] {
        let (mut stream, mut peer) = tokio::io::duplex(65536);
        let (tx, _rx) = mpsc::channel(8);
        let mut typed = State::new();
        let mut pending = VecDeque::from([
            NetCommand::SendChat {
                channel_id: "old-node-channel".into(),
                content: "old message".into(),
                reply_to: None,
            },
            NetCommand::JoinChannel {
                channel_id: "old-voice".into(),
            },
        ]);
        let mut job = RefreshTask {
            task: Some(tokio::spawn(async {
                std::future::pending::<Result<Vec<u8>>>().await
            })),
        };
        let aborted = job.task.as_ref().unwrap().abort_handle();
        if session_end {
            drop(job);
            pending.clear();
        } else {
            cancel(&mut job, &mut pending);
            drop(job);
        }
        tokio::task::yield_now().await;
        assert!(aborted.is_finished());
        let mut channels = vec!["new-node-channel".to_owned()];
        actions(
            &mut stream,
            &mut 2,
            &mut channels,
            &mut pending,
            &mut typed,
            Negotiated::all(),
            &tx,
        )
        .await
        .unwrap();
        assert_eq!(channels, vec!["new-node-channel"]);
        assert!(
            tokio::time::timeout(Duration::from_millis(5), framing::read(&mut peer))
                .await
                .is_err()
        );
    }
}
#[test]
fn pending_actions_are_bounded_coalesce_duplicate_joins_and_leave_cancels_channel() {
    let mut pending = VecDeque::new();
    for _ in 0..100 {
        assert!(enqueue(
            &mut pending,
            NetCommand::JoinChannel {
                channel_id: "voice".into()
            }
        ));
    }
    assert_eq!(pending.len(), 1);
    for _ in 0..31 {
        assert!(enqueue(
            &mut pending,
            NetCommand::SendChat {
                channel_id: "general".into(),
                content: "message".into(),
                reply_to: None
            }
        ));
    }
    assert!(!enqueue(
        &mut pending,
        NetCommand::JoinChannel {
            channel_id: "overflow".into()
        }
    ));
    cancel_channel(&mut pending, "voice");
    assert_eq!(pending.len(), 31);
    cancel_channel(&mut pending, "general");
    assert!(pending.is_empty());
}
#[tokio::test]
async fn fresh_proof_precedes_chat_and_voice_join_without_disconnect_or_duplicate_join() {
    let (mut stream, mut peer) = tokio::io::duplex(65536);
    let (tx, _rx) = mpsc::channel(8);
    let mut typed = State::new();
    let mut pending = VecDeque::from([
        NetCommand::SendChat {
            channel_id: "general".into(),
            content: "new message".into(),
            reply_to: None,
        },
        NetCommand::JoinChannel {
            channel_id: "voice-room".into(),
        },
        NetCommand::AttachmentUpload {
            request_id: "image".into(),
            channel_id: "general".into(),
            data: vec![1, 2, 3],
        },
    ]);
    let mut channels = vec!["general".to_owned()];
    let mut seq = 0;
    let mut last = None;
    send(
        true,
        &mut stream,
        &mut seq,
        b"signed fresh proof".to_vec(),
        &mut last,
    )
    .await
    .unwrap();
    actions(
        &mut stream,
        &mut seq,
        &mut channels,
        &mut pending,
        &mut typed,
        Negotiated::all(),
        &tx,
    )
    .await
    .unwrap();
    let proof = framing::read_client_frame(&mut peer).await.unwrap();
    assert_eq!(legacy_id(&proof), Some(PID_PROFILE_UPDATE));
    let chat = framing::read_client_frame(&mut peer).await.unwrap();
    assert!(matches!(
        chat.body,
        Some(client_frame::Body::SendChatMessage(_))
    ));
    let join = framing::read_client_frame(&mut peer).await.unwrap();
    assert!(matches!(
        join.body,
        Some(client_frame::Body::JoinChannel(_))
    ));
    let image = framing::read_client_frame(&mut peer).await.unwrap();
    assert_eq!(legacy_id(&image), Some(PID_ATTACHMENT_UPLOAD));
    assert!(pending.is_empty());
    assert_eq!(channels, vec!["general", "voice-room"]);
    assert!(!due(true, Some(Instant::now())));
    assert!(due(true, None));
}
use super::Result;
