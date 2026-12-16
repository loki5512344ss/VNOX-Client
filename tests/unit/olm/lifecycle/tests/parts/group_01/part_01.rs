use std::time::{Duration, Instant};

use crate::crypto::identity;
use crate::olm_store::Action;
use crate::olm_store::Machine;
use crate::olm_store::Request;

fn fixture() -> (tempfile::TempDir, Machine, String) {
    let directory = tempfile::tempdir().unwrap();
    let identity = identity::generate("olm-lifecycle");
    let machine = Machine::open(&directory.path().join("olm.json"), &identity, "fixture").unwrap();
    (directory, machine, identity.pubkey_hex)
}

fn registration(actions: &[Action]) -> crate::proto::devices::DeviceRequest {
    actions
        .iter()
        .find_map(|action| match action {
            Action::Request(Request::Device(request)) => Some(request.clone()),
            _ => None,
        })
        .expect("registration request")
}

fn registered(request: &crate::proto::devices::DeviceRequest, device_id: &str) -> crate::proto::devices::DeviceResult {
    let Some(crate::proto::devices::device_request::Body::Register(register)) = request.body.as_ref() else {
        panic!("register")
    };
    crate::proto::devices::DeviceResult {
        request_id: request.request_id.clone(),
        outcome: Some(crate::proto::devices::device_result::Outcome::Result(crate::proto::devices::DeviceReply {
            body: Some(crate::proto::devices::device_reply::Body::Register(
                crate::proto::devices::DeviceRegisterReply {
                    device: Some(crate::proto::devices::PublicDevice {
                        account_id: "ef47d733-2f39-43ac-afd7-687491c697d3".into(),
                        device_id: device_id.into(),
                        bundle: register.bundle.clone(),
                    }),
                },
            )),
        })),
    }
}

#[test]
fn registration_rejects_another_auth_device_without_binding_account() {
    let (_directory, mut machine, _) = fixture();
    let now = Instant::now();
    let request = registration(&machine.start(now).unwrap());
    let response = registered(&request, &"aa".repeat(32));
    assert!(machine.device_result(response, now).is_err());
    assert!(!machine.is_ready());
}

#[test]
fn registration_rejects_changed_olm_bundle() {
    let (_directory, mut machine, device_id) = fixture();
    let now = Instant::now();
    let request = registration(&machine.start(now).unwrap());
    let mut response = registered(&request, &device_id);
    if let Some(crate::proto::devices::device_result::Outcome::Result(result)) = &mut response.outcome
        && let Some(crate::proto::devices::device_reply::Body::Register(reply)) = &mut result.body
    {
        reply
            .device
            .as_mut()
            .unwrap()
            .bundle
            .as_mut()
            .unwrap()
            .identity_curve25519[0] ^= 1;
    }
    assert!(machine.device_result(response, now).is_err());
    assert!(!machine.is_ready());
}

#[test]
fn prekey_persistence_failure_stops_instead_of_reporting_capacity_deferral() {
    let directory = tempfile::tempdir().unwrap();
    let identity = identity::generate("prekey-failure");
    let own = directory.path().join("own");
    let mut machine = Machine::open(&own.join("store"), &identity, "fixture").unwrap();
    let now = Instant::now();
    let register = registration(&machine.start(now).unwrap());
    let count = registration(
        &machine
            .device_result(registered(&register, &identity.pubkey_hex), now)
            .unwrap(),
    );
    std::fs::rename(&own, directory.path().join("saved-own")).unwrap();
    std::fs::write(&own, b"prevent snapshot commit").unwrap();
    let actions = machine
        .device_result(
            crate::proto::devices::DeviceResult {
                request_id: count.request_id,
                outcome: Some(crate::proto::devices::device_result::Outcome::Result(crate::proto::devices::DeviceReply {
                    body: Some(crate::proto::devices::device_reply::Body::PrekeyCount(
                        crate::proto::devices::DevicePrekeyCountReply { available: 0 },
                    )),
                })),
            },
            now,
        )
        .unwrap();
    assert!(
        actions
            .iter()
            .any(|action| matches!(action, Action::Unavailable))
    );
    assert!(actions.iter().any(|action| matches!(action, Action::Warning(message) if message.contains("reopen") && !message.contains("deferred"))));
    assert!(!machine.is_ready());
    assert!(
        !actions
            .iter()
            .any(|action| matches!(action, Action::Request(_)))
    );
    assert!(
        machine
            .tick(now + Duration::from_secs(3600))
            .unwrap()
            .is_empty()
    );
}

#[test]
fn registration_rejects_a_reply_for_another_request() {
    let (_directory, mut machine, device_id) = fixture();
    let now = Instant::now();
    let request = registration(&machine.start(now).unwrap());
    let mut response = registered(&request, &device_id);
    response.request_id = uuid::Uuid::new_v4().to_string();
    assert!(machine.device_result(response, now).is_err());
    assert!(!machine.is_ready());
    assert!(
        machine
            .device_result(registered(&request, &device_id), now)
            .is_ok()
    );
}

#[test]
fn registration_rejects_wrong_success_variant() {
    let (_directory, mut machine, _) = fixture();
    let now = Instant::now();
    let request = registration(&machine.start(now).unwrap());
    let response = crate::proto::devices::DeviceResult {
        request_id: request.request_id,
        outcome: Some(crate::proto::devices::device_result::Outcome::Result(crate::proto::devices::DeviceReply {
            body: Some(crate::proto::devices::device_reply::Body::List(crate::proto::devices::DeviceListReply {
                devices: vec![],
            })),
        })),
    };
    assert!(machine.device_result(response, now).is_err());
}

#[test]
fn delivery_reply_cannot_consume_a_pending_device_operation() {
    let (_directory, mut machine, device_id) = fixture();
    let now = Instant::now();
    let request = registration(&machine.start(now).unwrap());
    let reply = crate::proto::devices::ToDeviceResult {
        request_id: request.request_id.clone(),
        outcome: Some(crate::proto::devices::to_device_result::Outcome::Result(
            crate::proto::devices::ToDeviceReply {
                body: Some(crate::proto::devices::to_device_reply::Body::Pull(crate::proto::devices::ToDevicePullReply {
                    messages: vec![],
                    has_more: false,
                })),
            },
        )),
    };
    assert!(machine.delivery_result(reply, now).is_err());
    assert!(
        machine
            .device_result(registered(&request, &device_id), now)
            .is_ok()
    );
}

#[test]
fn registration_timeout_retries_exact_request_after_backoff() {
    let (_directory, mut machine, _) = fixture();
    let now = Instant::now();
    let request = registration(&machine.start(now).unwrap());
    let timed_out = machine.tick(now + Duration::from_secs(11)).unwrap();
    assert!(
        timed_out
            .iter()
            .any(|action| matches!(action, Action::Warning(_)))
    );
    assert!(
        !timed_out
            .iter()
            .any(|action| matches!(action, Action::Request(_)))
    );
    let retry = registration(&machine.tick(now + Duration::from_secs(15)).unwrap());
    assert_eq!(request, retry);
}

#[test]
fn unsupported_or_uninitialized_olm_cannot_queue_plaintext_messages() {
    let (_directory, mut machine, _) = fixture();
    assert!(
        machine
            .send(
                "ef47d733-2f39-43ac-afd7-687491c697d3",
                "message",
                "secret",
                1,
                Instant::now()
            )
            .is_err()
    );
}

fn publishing(machine: &mut Machine, device_id: &str, now: Instant) -> crate::proto::devices::DeviceRequest {
    let request = registration(&machine.start(now).unwrap());
    let count = registration(
        &machine
            .device_result(registered(&request, device_id), now)
            .unwrap(),
    );
    registration(
        &machine
            .device_result(
                crate::proto::devices::DeviceResult {
                    request_id: count.request_id,
                    outcome: Some(crate::proto::devices::device_result::Outcome::Result(crate::proto::devices::DeviceReply {
                        body: Some(crate::proto::devices::device_reply::Body::PrekeyCount(
                            crate::proto::devices::DevicePrekeyCountReply { available: 0 },
                        )),
                    })),
                },
                now,
            )
            .unwrap(),
    )
}

#[test]
fn uncertain_publish_timeout_never_replays_old_key_material() {
    let (_directory, mut machine, device_id) = fixture();
    let now = Instant::now();
    let original = publishing(&mut machine, &device_id, now);
    assert!(matches!(
        original.body,
        Some(crate::proto::devices::device_request::Body::PublishPrekeys(_))
    ));
    let actions = machine.tick(now + Duration::from_secs(11)).unwrap();
    assert!(
        actions
            .iter()
            .any(|action| matches!(action, Action::Warning(_)))
    );
    for action in machine.tick(now + Duration::from_secs(15)).unwrap() {
        if let Action::Request(Request::Device(request)) = action {
            assert_ne!(request.request_id, original.request_id);
            assert!(!matches!(
                request.body,
                Some(crate::proto::devices::device_request::Body::PublishPrekeys(_))
            ));
        }
    }
}
