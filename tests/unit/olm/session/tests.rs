use super::olm::reject_olm_send;
use super::{command_for_session, drive_olm};
use crate::crypto::identity;
use crate::net;
use crate::net::SessionOptions;
use crate::net::dm::devices::{Negotiated, State, Writer};
use crate::net::dm::olm::Action;
use crate::net::dm::olm::Machine;
use crate::net::dm::olm::Request;
use crate::net::trust::TrustStore;
use crate::proto::framing;
use crate::proto::types::NetCommand;
use crate::proto::v5::{self, client_frame};

fn send() -> NetCommand {
    NetCommand::OlmSend {
        recipient_account_id: "22222222-2222-4222-8222-222222222222".into(),
        message_id: "33333333-3333-4333-8333-333333333333".into(),
        content: "draft".into(),
        timestamp: 1,
    }
}

#[tokio::test]
async fn rejected_send_on_stopped_machine_emits_current_session_unavailable() {
    let directory = tempfile::tempdir().unwrap();
    let identity = identity::generate("stopped-send");
    let mut machine = Machine::open(&directory.path().join("store"), &identity, "fixture").unwrap();
    machine.stop();
    let (events, mut receiver) = tokio::sync::mpsc::channel(4);
    reject_olm_send(&mut machine, "draft-id", "current", &events).await;
    assert!(
        matches!(receiver.try_recv(), Ok(crate::proto::types::NetEvent::OlmSendRejected { session_id, message_id }) if session_id == "current" && message_id == "draft-id")
    );
    assert!(
        matches!(receiver.try_recv(), Ok(crate::proto::types::NetEvent::OlmUnavailable { session_id }) if session_id == "current")
    );
    assert!(
        matches!(receiver.try_recv(), Ok(crate::proto::types::NetEvent::OlmWarning { session_id, message }) if session_id == "current" && message.contains("Reopen safely") && message.contains("draft"))
    );
    assert!(receiver.try_recv().is_err());
}

#[test]
fn olm_commands_require_the_original_authenticated_session() {
    assert!(command_for_session(send(), "current").is_none());
    for session in ["current", "old-node"] {
        let command = NetCommand::ForSession {
            session_id: session.into(),
            command: Box::new(send()),
        };
        assert_eq!(
            command_for_session(command, "current").is_some(),
            session == "current"
        );
    }
}

#[test]
fn ordinary_text_and_voice_commands_keep_their_existing_routes() {
    assert!(matches!(
        command_for_session(
            NetCommand::SendChat {
                channel_id: "text".into(),
                content: "hello".into(),
                reply_to: None
            },
            "current"
        ),
        Some(NetCommand::SendChat { .. })
    ));
    assert!(matches!(
        command_for_session(
            NetCommand::SendVoice {
                channel_id: 42,
                voice_seq: 1,
                timestamp: 2,
                opus_data: vec![1]
            },
            "current"
        ),
        Some(NetCommand::SendVoice { .. })
    ));
}

#[tokio::test]
async fn default_observer_forwards_and_outgoing_false_cannot_suppress_transport() {
    for suppress_outgoing in [false, true] {
        let directory = tempfile::tempdir().unwrap();
        let identity = identity::generate("observer");
        let mut machine =
            Machine::open(&directory.path().join("store"), &identity, "fixture").unwrap();
        let options = SessionOptions {
            trust: TrustStore::in_memory(),
            admission_proof: None,
            olm_state_dir: None,
            #[cfg(debug_assertions)]
            olm_test_observer: suppress_outgoing
                .then(|| std::sync::Arc::new(|_: net::OlmTestEvent| false) as _),
        };
        let request = crate::proto::devices::ToDeviceRequest {
            request_id: uuid::Uuid::new_v4().to_string(),
            body: Some(crate::proto::devices::to_device_request::Body::Pull(
                crate::proto::devices::ToDevicePull { limit: 16 },
            )),
        };
        let (mut outbound, mut reader) = tokio::io::duplex(1024);
        let (events, _receiver) = tokio::sync::mpsc::channel(4);
        let mut seq = 0;
        let mut state = State::new();
        let mut writer = Writer {
            state: &mut state,
            negotiated: Negotiated::all(),
            stream: &mut outbound,
            seq: &mut seq,
            events: &events,
        };
        drive_olm(
            &mut machine,
            Ok(vec![Action::Request(Request::Delivery(request.clone()))]),
            "current",
            &mut writer,
            &options,
        )
        .await
        .unwrap();
        let frame = framing::read_client_frame(&mut reader).await.unwrap();
        assert_ne!(frame.request_id, 0);
        assert_eq!(
            frame.body,
            Some(client_frame::Body::PullToDevice(v5::PullToDevice {
                limit: 16
            }))
        );
        assert_eq!(seq, 1);
    }
}
