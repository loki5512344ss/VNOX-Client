use crate::crypto::identity;
use crate::olm_store::Action;
use crate::olm_store::Machine;
use crate::olm_store::Request;
use crate::proto::wire;
use std::time::{Duration, Instant};

const OWN: &str = "ef47d733-2f39-43ac-afd7-687491c697d3";
const SENDER: &str = "22222222-2222-4222-8222-222222222222";

fn request(actions: &[Action]) -> Request {
    actions
        .iter()
        .find_map(|action| {
            if let Action::Request(request) = action {
                Some(request.clone())
            } else {
                None
            }
        })
        .unwrap()
}

fn device_reply(request_id: String, body: wire::device_reply::Body) -> wire::DeviceResult {
    wire::DeviceResult {
        request_id,
        outcome: Some(wire::device_result::Outcome::Result(wire::DeviceReply {
            body: Some(body),
        })),
    }
}

fn pull_reply(request_id: String, messages: Vec<wire::ToDeviceEnvelope>) -> wire::ToDeviceResult {
    wire::ToDeviceResult {
        request_id,
        outcome: Some(wire::to_device_result::Outcome::Result(
            wire::ToDeviceReply {
                body: Some(wire::to_device_reply::Body::Pull(wire::ToDevicePullReply {
                    messages,
                    has_more: false,
                })),
            },
        )),
    }
}

struct Fixture {
    _directory: tempfile::TempDir,
    machine: Machine,
    sender: wire::PublicDevice,
    envelope: wire::ToDeviceEnvelope,
    pull_id: String,
    now: Instant,
}
impl Fixture {
    fn new() -> Self {
        let directory = tempfile::tempdir().unwrap();
        let identity = identity::generate("receiver");
        let sender_identity = identity::generate("sender");
        let mut machine =
            Machine::open(&directory.path().join("own/store"), &identity, "fixture").unwrap();
        let now = Instant::now();
        let Request::Device(register) = request(&machine.start(now).unwrap()) else {
            panic!("register")
        };
        let Some(wire::device_request::Body::Register(body)) = register.body else {
            panic!("register")
        };
        let own = wire::PublicDevice {
            account_id: OWN.into(),
            device_id: identity.pubkey_hex,
            bundle: body.bundle,
        };
        let Request::Device(count) = request(
            &machine
                .device_result(
                    device_reply(
                        register.request_id,
                        wire::device_reply::Body::Register(wire::DeviceRegisterReply {
                            device: Some(own.clone()),
                        }),
                    ),
                    now,
                )
                .unwrap(),
        ) else {
            panic!("count")
        };
        let Request::Device(publish) = request(
            &machine
                .device_result(
                    device_reply(
                        count.request_id,
                        wire::device_reply::Body::PrekeyCount(wire::DevicePrekeyCountReply {
                            available: 0,
                        }),
                    ),
                    now,
                )
                .unwrap(),
        ) else {
            panic!("publish")
        };
        let Some(wire::device_request::Body::PublishPrekeys(keys)) = publish.body else {
            panic!("publish")
        };
        let Request::Delivery(pull) = request(
            &machine
                .device_result(
                    device_reply(
                        publish.request_id,
                        wire::device_reply::Body::PublishPrekeys(wire::DevicePublishPrekeysReply {
                            available: 32,
                        }),
                    ),
                    now,
                )
                .unwrap(),
        ) else {
            panic!("pull")
        };
        let mut sender = crate::crypto::store::OlmStore::open(
            directory.path().join("sender/store"),
            &sender_identity,
            "fixture",
        )
        .unwrap();
        sender.bind_account(SENDER).unwrap();
        sender.ensure_session(&own, keys.prekeys.first()).unwrap();
        let peer = wire::PublicDevice {
            account_id: SENDER.into(),
            device_id: sender_identity.pubkey_hex,
            bundle: Some(sender.bundle()),
        };
        let send = sender
            .prepare(
                SENDER,
                &own,
                &uuid::Uuid::new_v4().to_string(),
                "authenticated secret",
                123,
            )
            .unwrap();
        let Some(wire::to_device_request::Body::Send(body)) = send.body else {
            panic!("send")
        };
        let envelope = wire::ToDeviceEnvelope {
            delivery_id: uuid::Uuid::new_v4().to_string(),
            ordinal: "1".into(),
            sender_account_id: SENDER.into(),
            sender_device_id: peer.device_id.clone(),
            sender_key: peer.bundle.as_ref().unwrap().identity_curve25519.clone(),
            algorithm: body.algorithm,
            message_type: body.message_type,
            ciphertext: body.ciphertext,
        };
        Self {
            _directory: directory,
            machine,
            sender: peer,
            envelope,
            pull_id: pull.request_id,
            now,
        }
    }

    fn deliver(&mut self, envelope: wire::ToDeviceEnvelope) -> Vec<Action> {
        let actions = self
            .machine
            .delivery_result(pull_reply(self.pull_id.clone(), vec![envelope]), self.now)
            .unwrap();
        let Request::Device(directory) = request(&actions) else {
            panic!("sender directory")
        };
        self.machine
            .device_result(
                device_reply(
                    directory.request_id,
                    wire::device_reply::Body::List(wire::DeviceListReply {
                        devices: vec![self.sender.clone()],
                    }),
                ),
                self.now,
            )
            .unwrap()
    }
}

#[test]
fn authenticated_message_is_committed_before_ack_and_redelivery_is_safe() {
    let mut fixture = Fixture::new();
    let actions = fixture.deliver(fixture.envelope.clone());
    assert_eq!(
        actions
            .iter()
            .filter(|action| matches!(action, Action::Message(_)))
            .count(),
        1
    );
    let Request::Delivery(ack) = request(&actions) else {
        panic!("ACK")
    };
    assert!(
        matches!(ack.body,Some(wire::to_device_request::Body::Ack(ref body)) if body.delivery_ids == vec![fixture.envelope.delivery_id.clone()])
    );
    fixture
        .machine
        .delivery_result(
            wire::ToDeviceResult {
                request_id: ack.request_id,
                outcome: Some(wire::to_device_result::Outcome::Result(
                    wire::ToDeviceReply {
                        body: Some(wire::to_device_reply::Body::Ack(wire::ToDeviceAckReply {
                            removed: 1,
                        })),
                    },
                )),
            },
            fixture.now,
        )
        .unwrap();
    fixture.now += Duration::from_secs(3);
    let Request::Delivery(pull) = request(&fixture.machine.tick(fixture.now).unwrap()) else {
        panic!("pull")
    };
    fixture.pull_id = pull.request_id;
    let actions = fixture.deliver(fixture.envelope.clone());
    assert!(
        !actions
            .iter()
            .any(|action| matches!(action, Action::Message(_)))
    );
    assert!(matches!(
        request(&actions),
        Request::Delivery(wire::ToDeviceRequest {
            body: Some(wire::to_device_request::Body::Ack(_)),
            ..
        })
    ));
}

#[test]
fn failed_authentication_never_acks_and_backs_off_polling() {
    let mut fixture = Fixture::new();
    let mut corrupted = fixture.envelope.clone();
    corrupted.ciphertext[0] ^= 1;
    let actions = fixture.deliver(corrupted);
    assert!(
        actions
            .iter()
            .any(|action| matches!(action, Action::Warning(_)))
    );
    assert!(!actions.iter().any(|action| matches!(
        action,
        Action::Request(Request::Delivery(wire::ToDeviceRequest {
            body: Some(wire::to_device_request::Body::Ack(_)),
            ..
        }))
    )));
    let actions = fixture
        .machine
        .tick(fixture.now + Duration::from_secs(3))
        .unwrap();
    assert!(!actions.iter().any(|action| matches!(
        action,
        Action::Request(Request::Delivery(wire::ToDeviceRequest {
            body: Some(wire::to_device_request::Body::Pull(_)),
            ..
        }))
    )));
}

#[test]
fn receive_persistence_failure_revokes_readiness_stops_and_never_acks() {
    let mut fixture = Fixture::new();
    let directory = fixture._directory.path().join("own");
    std::fs::rename(&directory, fixture._directory.path().join("saved-own")).unwrap();
    std::fs::write(&directory, b"prevent snapshot commit").unwrap();
    let actions = fixture.deliver(fixture.envelope.clone());
    assert!(
        actions
            .iter()
            .any(|action| matches!(action, Action::Unavailable))
    );
    assert!(
        actions
            .iter()
            .any(|action| matches!(action, Action::Warning(message) if message.contains("reopen")))
    );
    assert!(
        !actions
            .iter()
            .any(|action| matches!(action, Action::Request(_) | Action::Message(_)))
    );
    assert!(!fixture.machine.is_ready());
    assert!(
        fixture
            .machine
            .tick(fixture.now + Duration::from_secs(3600))
            .unwrap()
            .is_empty()
    );
}
