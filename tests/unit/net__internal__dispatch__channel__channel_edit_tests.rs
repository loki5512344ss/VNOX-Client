use super::{ChannelEditPayload, NetEvent, PID_CHANNEL_EDIT, mpsc, wire};

#[tokio::test]
async fn existing_channel_edit_packet_reaches_named_event() {
    let (tx, mut rx) = mpsc::channel(1);
    let bytes = wire::encode(&ChannelEditPayload {
        channel_id: "global".into(),
        channel_name: "Renamed".into(),
        parent_id: None,
        position: None,
    })
    .unwrap();
    super::super::incoming(PID_CHANNEL_EDIT, &bytes, &tx)
        .await
        .unwrap();
    assert!(
        matches!(rx.recv().await.unwrap(),NetEvent::ChannelEdited{channel_id,channel_name,..} if channel_id=="global" && channel_name=="Renamed")
    );
}
