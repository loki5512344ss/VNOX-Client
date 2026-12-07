//! Network state-machine regressions independent of the UI executor's tests.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
pub use vnox_client::{crypto, proto};
#[path = "../src/net/dm/olm/mod.rs"]
#[allow(dead_code)]
mod olm_store;

use olm_store::{Action, Machine, Request};
use proto::wire;
use std::time::{Duration, Instant};

const OWN: &str = "11111111-1111-4111-8111-111111111111";
const PEER: &str = "22222222-2222-4222-8222-222222222222";

fn device_request(actions: &[Action]) -> wire::DeviceRequest {
    actions
        .iter()
        .find_map(|a| match a {
            Action::Request(Request::Device(r)) => Some(r.clone()),
            _ => None,
        })
        .expect("device request")
}

fn reply(request: &wire::DeviceRequest, body: wire::device_reply::Body) -> wire::DeviceResult {
    wire::DeviceResult {
        request_id: request.request_id.clone(),
        outcome: Some(wire::device_result::Outcome::Result(wire::DeviceReply {
            body: Some(body),
        })),
    }
}

fn ready() -> (tempfile::TempDir, Machine, Instant) {
    let dir = tempfile::tempdir().unwrap();
    let identity = crypto::identity::generate("wave2");
    let mut machine = Machine::open(&dir.path().join("state.olm"), &identity, "fixture").unwrap();
    let now = Instant::now();
    let register = device_request(&machine.start(now).unwrap());
    let Some(wire::device_request::Body::Register(body)) = &register.body else {
        panic!()
    };
    let count = device_request(
        &machine
            .device_result(
                reply(
                    &register,
                    wire::device_reply::Body::Register(wire::DeviceRegisterReply {
                        device: Some(wire::PublicDevice {
                            account_id: OWN.into(),
                            device_id: identity.pubkey_hex,
                            bundle: body.bundle.clone(),
                        }),
                    }),
                ),
                now,
            )
            .unwrap(),
    );
    let actions = machine
        .device_result(
            reply(
                &count,
                wire::device_reply::Body::PrekeyCount(wire::DevicePrekeyCountReply {
                    available: 32,
                }),
            ),
            now,
        )
        .unwrap();
    let request = actions
        .into_iter()
        .find_map(|a| match a {
            Action::Request(Request::Delivery(r)) => Some(r),
            _ => None,
        })
        .unwrap();
    machine
        .delivery_result(
            wire::ToDeviceResult {
                request_id: request.request_id,
                outcome: Some(wire::to_device_result::Outcome::Result(
                    wire::ToDeviceReply {
                        body: Some(wire::to_device_reply::Body::Pull(wire::ToDevicePullReply {
                            messages: vec![],
                            has_more: false,
                        })),
                    },
                )),
            },
            now,
        )
        .unwrap();
    (dir, machine, now)
}

#[test]
fn empty_recipient_directory_fails_one_job_without_stopping_queue() {
    let (_dir, mut machine, now) = ready();
    let first = uuid::Uuid::new_v4().to_string();
    let second = uuid::Uuid::new_v4().to_string();
    let request = device_request(&machine.send(PEER, &first, "one", 1, now).unwrap());
    machine.send(PEER, &second, "two", 2, now).unwrap();
    let result = machine.device_result(
        reply(
            &request,
            wire::device_reply::Body::List(wire::DeviceListReply { devices: vec![] }),
        ),
        now,
    );
    assert!(
        result.is_ok(),
        "no devices is a message failure, not a cryptographic machine error"
    );
    let actions = result.unwrap();
    assert!(machine.is_ready());
    assert!(actions.iter().any(|action| matches!(action, Action::Failed { id, reason: proto::types::OlmSendFailure::NoDevices, .. } if id == &first)));
    assert!(actions.iter().any(|a| matches!(a, Action::Request(Request::Device(r)) if matches!(&r.body, Some(wire::device_request::Body::List(_))))));
}

#[test]
fn changed_identity_blocks_queued_and_new_sends_until_exact_explicit_trust() {
    let (dir, mut machine, now) = ready();
    let identity = crypto::identity::generate("recipient");
    let mut store =
        crypto::store::OlmStore::open(dir.path().join("recipient"), &identity, "fixture").unwrap();
    store.bind_account(PEER).unwrap();
    let old = wire::PublicDevice {
        account_id: PEER.into(),
        device_id: identity.pubkey_hex,
        bundle: Some(store.bundle()),
    };
    let first = uuid::Uuid::new_v4().to_string();
    let directory = device_request(&machine.send(PEER, &first, "first", 1, now).unwrap());
    let claim = device_request(
        &machine
            .device_result(
                reply(
                    &directory,
                    wire::device_reply::Body::List(wire::DeviceListReply {
                        devices: vec![old.clone()],
                    }),
                ),
                now,
            )
            .unwrap(),
    );
    let actions = machine
        .device_result(
            reply(
                &claim,
                wire::device_reply::Body::ClaimPrekey(wire::DeviceClaimPrekeyReply {
                    device: Some(old.clone()),
                    prekey: Some(store.generate_prekeys(1).unwrap().remove(0)),
                }),
            ),
            now,
        )
        .unwrap();
    assert!(!actions.iter().any(|action| matches!(
        action,
        Action::State {
            state: proto::types::OlmDeliveryState::Sent,
            ..
        }
    )));
    let send = actions
        .into_iter()
        .find_map(|action| match action {
            Action::Request(Request::Delivery(request)) => Some(request),
            _ => None,
        })
        .unwrap();
    let actions = machine
        .delivery_result(
            wire::ToDeviceResult {
                request_id: send.request_id,
                outcome: Some(wire::to_device_result::Outcome::Result(
                    wire::ToDeviceReply {
                        body: Some(wire::to_device_reply::Body::Send(wire::ToDeviceSendReply {
                            delivery_id: uuid::Uuid::new_v4().to_string(),
                            ordinal: "1".into(),
                        })),
                    },
                )),
            },
            now,
        )
        .unwrap();
    assert!(actions.iter().any(|action| matches!(action, Action::State { id, state: proto::types::OlmDeliveryState::Sent, .. } if id == &first)));
    let mut new = old.clone();
    new.bundle.as_mut().unwrap().identity_curve25519[0] ^= 1;
    let blocked = uuid::Uuid::new_v4().to_string();
    let queued = uuid::Uuid::new_v4().to_string();
    let directory = device_request(&machine.send(PEER, &blocked, "blocked", 2, now).unwrap());
    machine.send(PEER, &queued, "queued", 3, now).unwrap();
    let actions = machine
        .device_result(
            reply(
                &directory,
                wire::device_reply::Body::List(wire::DeviceListReply {
                    devices: vec![new.clone()],
                }),
            ),
            now,
        )
        .unwrap();
    assert!(machine.is_ready());
    assert!(actions.iter().any(|action| matches!(action, Action::IdentityChanged { expected, replacement } if expected == &old && replacement == &new)));
    for logical in [&blocked, &queued] {
        assert!(actions.iter().any(|action| matches!(action, Action::Failed { id, reason: proto::types::OlmSendFailure::IdentityChanged, .. } if id == logical)));
    }
    assert!(
        machine
            .send(
                PEER,
                &uuid::Uuid::new_v4().to_string(),
                "must block",
                4,
                now
            )
            .is_err()
    );
    assert!(
        machine
            .trust_device(&new, &old)
            .iter()
            .any(|action| matches!(
                action,
                Action::TrustResult {
                    accepted: false,
                    ..
                }
            ))
    );
    assert!(
        machine
            .trust_device(&old, &new)
            .iter()
            .any(|action| matches!(action, Action::TrustResult { accepted: true, .. }))
    );
    assert!(
        machine.tick(now).unwrap().is_empty(),
        "trust must not auto-retry failed jobs"
    );
    assert!(
        machine
            .send(
                PEER,
                &uuid::Uuid::new_v4().to_string(),
                "explicit retry",
                5,
                now
            )
            .is_ok()
    );
}

#[test]
fn queue_bound_includes_active_directory_job() {
    let (_dir, mut machine, now) = ready();
    for index in 0..64 {
        machine
            .send(
                PEER,
                &uuid::Uuid::new_v4().to_string(),
                "queued",
                index,
                now,
            )
            .unwrap();
    }
    assert!(
        machine
            .send(
                PEER,
                &uuid::Uuid::new_v4().to_string(),
                "overflow",
                65,
                now + Duration::from_millis(1)
            )
            .is_err(),
        "active job counts toward 64"
    );
}

#[test]
fn three_directory_timeouts_fail_the_message_without_stopping_other_conversations() {
    let (_dir, mut machine, now) = ready();
    let id = uuid::Uuid::new_v4().to_string();
    machine.send(PEER, &id, "will time out", 1, now).unwrap();
    for second in [10, 12, 22, 26] {
        machine.tick(now + Duration::from_secs(second)).unwrap();
    }
    let actions = machine.tick(now + Duration::from_secs(36)).unwrap();
    assert!(actions.iter().any(|action| matches!(action, Action::Failed { id: failed, reason: proto::types::OlmSendFailure::Timeout, .. } if failed == &id)));
    assert!(machine.is_ready());
}
