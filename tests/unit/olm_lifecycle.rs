use std::time::{Duration, Instant};

use crate::crypto::identity;
use crate::olm_store::Action;
use crate::olm_store::Machine;
use crate::olm_store::Request;
use crate::proto::wire;

fn fixture() -> (tempfile::TempDir, Machine, String) {
    let directory = tempfile::tempdir().unwrap();
    let identity = identity::generate("olm-lifecycle");
    let machine = Machine::open(&directory.path().join("olm.json"), &identity, "fixture").unwrap();
    (directory, machine, identity.pubkey_hex)
}

fn registration(actions: &[Action]) -> wire::DeviceRequest {
    actions
        .iter()
        .find_map(|action| match action {
            Action::Request(Request::Device(request)) => Some(request.clone()),
            _ => None,
        })
        .expect("registration request")
}

fn registered(request: &wire::DeviceRequest, device_id: &str) -> wire::DeviceResult {
    let Some(wire::device_request::Body::Register(register)) = request.body.as_ref() else {
        panic!("register")
    };
    wire::DeviceResult {
        request_id: request.request_id.clone(),
        outcome: Some(wire::device_result::Outcome::Result(wire::DeviceReply {
            body: Some(wire::device_reply::Body::Register(
                wire::DeviceRegisterReply {
                    device: Some(wire::PublicDevice {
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
    if let Some(wire::device_result::Outcome::Result(result)) = &mut response.outcome
        && let Some(wire::device_reply::Body::Register(reply)) = &mut result.body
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
            wire::DeviceResult {
                request_id: count.request_id,
                outcome: Some(wire::device_result::Outcome::Result(wire::DeviceReply {
                    body: Some(wire::device_reply::Body::PrekeyCount(
                        wire::DevicePrekeyCountReply { available: 0 },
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
    let response = wire::DeviceResult {
        request_id: request.request_id,
        outcome: Some(wire::device_result::Outcome::Result(wire::DeviceReply {
            body: Some(wire::device_reply::Body::List(wire::DeviceListReply {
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
    let reply = wire::ToDeviceResult {
        request_id: request.request_id.clone(),
        outcome: Some(wire::to_device_result::Outcome::Result(
            wire::ToDeviceReply {
                body: Some(wire::to_device_reply::Body::Pull(wire::ToDevicePullReply {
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

fn publishing(machine: &mut Machine, device_id: &str, now: Instant) -> wire::DeviceRequest {
    let request = registration(&machine.start(now).unwrap());
    let count = registration(
        &machine
            .device_result(registered(&request, device_id), now)
            .unwrap(),
    );
    registration(
        &machine
            .device_result(
                wire::DeviceResult {
                    request_id: count.request_id,
                    outcome: Some(wire::device_result::Outcome::Result(wire::DeviceReply {
                        body: Some(wire::device_reply::Body::PrekeyCount(
                            wire::DevicePrekeyCountReply { available: 0 },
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
        Some(wire::device_request::Body::PublishPrekeys(_))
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
                Some(wire::device_request::Body::PublishPrekeys(_))
            ));
        }
    }
}

#[test]
fn publish_application_error_abandons_the_non_idempotent_attempt() {
    let (_directory, mut machine, device_id) = fixture();
    let now = Instant::now();
    let original = publishing(&mut machine, &device_id, now);
    machine
        .device_result(
            wire::DeviceResult {
                request_id: original.request_id.clone(),
                outcome: Some(wire::device_result::Outcome::Error(wire::Phase1Error {
                    code: wire::Phase1ErrorCode::Internal as i32,
                    message: "storage unavailable".into(),
                })),
            },
            now,
        )
        .unwrap();
    for action in machine.tick(now + Duration::from_secs(15)).unwrap() {
        if let Action::Request(Request::Device(request)) = action {
            assert_ne!(request.request_id, original.request_id);
            assert!(!matches!(
                request.body,
                Some(wire::device_request::Body::PublishPrekeys(_))
            ));
        }
    }
}

#[test]
fn fatal_gateway_error_explicitly_revokes_olm_readiness() {
    let (_directory, mut machine, device_id) = fixture();
    let now = Instant::now();
    let request = registration(&machine.start(now).unwrap());
    let count = registration(
        &machine
            .device_result(registered(&request, &device_id), now)
            .unwrap(),
    );
    let actions = machine
        .device_result(
            wire::DeviceResult {
                request_id: count.request_id,
                outcome: Some(wire::device_result::Outcome::Error(wire::Phase1Error {
                    code: wire::Phase1ErrorCode::CapabilityRequired as i32,
                    message: "unsupported".into(),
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
    assert!(!machine.is_ready());
}

#[test]
fn restart_drains_a_second_bounded_window_of_durable_sends() {
    let directory = tempfile::tempdir().unwrap();
    let identity = identity::generate("recovery");
    let other = identity::generate("recipient");
    let account = "ef47d733-2f39-43ac-afd7-687491c697d3";
    let peer_account = "22222222-2222-4222-8222-222222222222";
    let mut store = crate::crypto::store::OlmStore::open(
        directory.path().join("olm.json"),
        &identity,
        "fixture",
    )
    .unwrap();
    store.bind_account(account).unwrap();
    let mut recipient = crate::crypto::store::OlmStore::open(
        directory.path().join("recipient/olm.json"),
        &other,
        "fixture",
    )
    .unwrap();
    recipient.bind_account(peer_account).unwrap();
    let peer = wire::PublicDevice {
        account_id: peer_account.into(),
        device_id: other.pubkey_hex,
        bundle: Some(recipient.bundle()),
    };
    store
        .ensure_session(&peer, recipient.generate_prekeys(1).unwrap().first())
        .unwrap();
    for _ in 0..70 {
        store
            .prepare(
                account,
                &peer,
                &uuid::Uuid::new_v4().to_string(),
                "durable backlog",
                1,
            )
            .unwrap();
    }
    drop(store);
    let mut machine =
        Machine::open(&directory.path().join("olm.json"), &identity, "fixture").unwrap();
    let now = Instant::now();
    let request = registration(&machine.start(now).unwrap());
    let mut actions = machine
        .device_result(registered(&request, &identity.pubkey_hex), now)
        .unwrap();
    let mut sent = std::collections::HashSet::new();
    for _ in 0..100 {
        let next = actions.into_iter().find_map(|action| match action {
            Action::Request(request) => Some(request),
            _ => None,
        });
        let Some(next) = next else {
            break;
        };
        actions = match next {
            Request::Device(request) => {
                assert!(matches!(
                    request.body,
                    Some(wire::device_request::Body::PrekeyCount(_))
                ));
                machine
                    .device_result(
                        wire::DeviceResult {
                            request_id: request.request_id,
                            outcome: Some(wire::device_result::Outcome::Result(
                                wire::DeviceReply {
                                    body: Some(wire::device_reply::Body::PrekeyCount(
                                        wire::DevicePrekeyCountReply { available: 32 },
                                    )),
                                },
                            )),
                        },
                        now,
                    )
                    .unwrap()
            }
            Request::Delivery(request) => {
                let body = match request.body.unwrap() {
                    wire::to_device_request::Body::Send(_) => {
                        assert!(
                            sent.insert(request.request_id.clone()),
                            "duplicate scheduling in one recovery pass"
                        );
                        wire::to_device_reply::Body::Send(wire::ToDeviceSendReply {
                            delivery_id: uuid::Uuid::new_v4().to_string(),
                            ordinal: "1".into(),
                        })
                    }
                    wire::to_device_request::Body::Pull(_) => {
                        wire::to_device_reply::Body::Pull(wire::ToDevicePullReply {
                            messages: vec![],
                            has_more: false,
                        })
                    }
                    _ => panic!("unexpected recovery request"),
                };
                machine
                    .delivery_result(
                        wire::ToDeviceResult {
                            request_id: request.request_id,
                            outcome: Some(wire::to_device_result::Outcome::Result(
                                wire::ToDeviceReply { body: Some(body) },
                            )),
                        },
                        now,
                    )
                    .unwrap()
            }
        };
    }
    assert_eq!(
        sent.len(),
        70,
        "eligible durable sends beyond the first 64 must be recovered"
    );
}

#[test]
fn retained_claim_recovery_survives_an_already_received_inbound_bootstrap() {
    let directory = tempfile::tempdir().unwrap();
    let identity = identity::generate("claim-receiver");
    let sender_identity = identity::generate("claim-sender");
    let own_account = "ef47d733-2f39-43ac-afd7-687491c697d3";
    let peer_account = "22222222-2222-4222-8222-222222222222";
    let path = directory.path().join("own/store");
    let mut own_store = crate::crypto::store::OlmStore::open(&path, &identity, "fixture").unwrap();
    own_store.bind_account(own_account).unwrap();
    let mut sender_store = crate::crypto::store::OlmStore::open(
        directory.path().join("sender/store"),
        &sender_identity,
        "fixture",
    )
    .unwrap();
    sender_store.bind_account(peer_account).unwrap();
    let own = wire::PublicDevice {
        account_id: own_account.into(),
        device_id: identity.pubkey_hex.clone(),
        bundle: Some(own_store.bundle()),
    };
    let peer = wire::PublicDevice {
        account_id: peer_account.into(),
        device_id: sender_identity.pubkey_hex.clone(),
        bundle: Some(sender_store.bundle()),
    };
    let claim = own_store.pending_claim(&peer).unwrap();
    sender_store
        .ensure_session(&own, own_store.generate_prekeys(1).unwrap().first())
        .unwrap();
    let request = sender_store
        .prepare(
            peer_account,
            &own,
            &uuid::Uuid::new_v4().to_string(),
            "inbound race",
            1,
        )
        .unwrap();
    let Some(wire::to_device_request::Body::Send(body)) = request.body else {
        panic!("send")
    };
    own_store
        .receive(
            own_account,
            &wire::ToDeviceEnvelope {
                delivery_id: uuid::Uuid::new_v4().to_string(),
                ordinal: "1".into(),
                sender_account_id: peer_account.into(),
                sender_device_id: peer.device_id.clone(),
                sender_key: peer.bundle.as_ref().unwrap().identity_curve25519.clone(),
                algorithm: body.algorithm,
                message_type: body.message_type,
                ciphertext: body.ciphertext,
            },
            &peer,
        )
        .unwrap();
    assert!(own_store.has_session(peer_account, &peer.device_id));
    assert_eq!(own_store.claims(), vec![claim.clone()]);
    drop(own_store);
    let mut machine = Machine::open(&path, &identity, "fixture").unwrap();
    let now = Instant::now();
    let request = registration(&machine.start(now).unwrap());
    let count = registration(
        &machine
            .device_result(registered(&request, &identity.pubkey_hex), now)
            .unwrap(),
    );
    let actions = machine
        .device_result(
            wire::DeviceResult {
                request_id: count.request_id,
                outcome: Some(wire::device_result::Outcome::Result(wire::DeviceReply {
                    body: Some(wire::device_reply::Body::PrekeyCount(
                        wire::DevicePrekeyCountReply { available: 32 },
                    )),
                })),
            },
            now,
        )
        .unwrap();
    let Request::Delivery(pull) = actions
        .into_iter()
        .find_map(|action| {
            if let Action::Request(request) = action {
                Some(request)
            } else {
                None
            }
        })
        .unwrap()
    else {
        panic!("pull")
    };
    let actions = machine
        .delivery_result(
            wire::ToDeviceResult {
                request_id: pull.request_id,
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
    let directory_request = registration(&actions);
    let actions = machine
        .device_result(
            wire::DeviceResult {
                request_id: directory_request.request_id,
                outcome: Some(wire::device_result::Outcome::Result(wire::DeviceReply {
                    body: Some(wire::device_reply::Body::List(wire::DeviceListReply {
                        devices: vec![peer],
                    })),
                })),
            },
            now,
        )
        .unwrap();
    assert_eq!(
        registration(&actions),
        claim,
        "recovery must replay the original claim even after inbound session establishment"
    );
}

#[test]
fn fanout_acceptance_waits_for_every_claim_and_all_ciphertexts_survive_crash() {
    let directory = tempfile::tempdir().unwrap();
    let identity = identity::generate("fanout");
    let peer_account = "22222222-2222-4222-8222-222222222222";
    let path = directory.path().join("own/store");
    let mut peers = Vec::new();
    let mut keys = Vec::new();
    for index in 0..2 {
        let identity = identity::generate("fanout-recipient");
        let mut store = crate::crypto::store::OlmStore::open(
            directory.path().join(format!("peer{index}/store")),
            &identity,
            "fixture",
        )
        .unwrap();
        store.bind_account(peer_account).unwrap();
        peers.push(wire::PublicDevice {
            account_id: peer_account.into(),
            device_id: identity.pubkey_hex,
            bundle: Some(store.bundle()),
        });
        keys.push(store.generate_prekeys(1).unwrap().remove(0));
    }
    let mut machine = Machine::open(&path, &identity, "fixture").unwrap();
    let now = Instant::now();
    let register = registration(&machine.start(now).unwrap());
    let count = registration(
        &machine
            .device_result(registered(&register, &identity.pubkey_hex), now)
            .unwrap(),
    );
    let actions = machine
        .device_result(
            wire::DeviceResult {
                request_id: count.request_id,
                outcome: Some(wire::device_result::Outcome::Result(wire::DeviceReply {
                    body: Some(wire::device_reply::Body::PrekeyCount(
                        wire::DevicePrekeyCountReply { available: 32 },
                    )),
                })),
            },
            now,
        )
        .unwrap();
    let Request::Delivery(pull) = actions
        .into_iter()
        .find_map(|action| {
            if let Action::Request(request) = action {
                Some(request)
            } else {
                None
            }
        })
        .unwrap()
    else {
        panic!("pull")
    };
    let logical = uuid::Uuid::new_v4().to_string();
    assert!(
        machine
            .send(peer_account, &logical, "atomic fanout draft", 1, now)
            .unwrap()
            .is_empty()
    );
    let directory_request = registration(
        &machine
            .delivery_result(
                wire::ToDeviceResult {
                    request_id: pull.request_id,
                    outcome: Some(wire::to_device_result::Outcome::Result(
                        wire::ToDeviceReply {
                            body: Some(wire::to_device_reply::Body::Pull(
                                wire::ToDevicePullReply {
                                    messages: vec![],
                                    has_more: false,
                                },
                            )),
                        },
                    )),
                },
                now,
            )
            .unwrap(),
    );
    let mut actions = machine
        .device_result(
            wire::DeviceResult {
                request_id: directory_request.request_id,
                outcome: Some(wire::device_result::Outcome::Result(wire::DeviceReply {
                    body: Some(wire::device_reply::Body::List(wire::DeviceListReply {
                        devices: peers.clone(),
                    })),
                })),
            },
            now,
        )
        .unwrap();
    for (peer, prekey) in peers.iter().zip(keys) {
        assert!(
            !actions
                .iter()
                .any(|action| matches!(action, Action::Message(_))),
            "draft cannot be accepted while any selected session is missing"
        );
        let claim = registration(&actions);
        actions = machine
            .device_result(
                wire::DeviceResult {
                    request_id: claim.request_id,
                    outcome: Some(wire::device_result::Outcome::Result(wire::DeviceReply {
                        body: Some(wire::device_reply::Body::ClaimPrekey(
                            wire::DeviceClaimPrekeyReply {
                                device: Some(peer.clone()),
                                prekey: Some(prekey),
                            },
                        )),
                    })),
                },
                now,
            )
            .unwrap();
    }
    assert_eq!(
        actions
            .iter()
            .filter(
                |action| matches!(action,Action::Message(message) if message.message_id == logical)
            )
            .count(),
        1
    );
    drop(machine); // Crash before the first send receipt or second device transport.
    let store = crate::crypto::store::OlmStore::open(&path, &identity, "fixture").unwrap();
    let pending = store.pending();
    assert_eq!(
        pending.len(),
        2,
        "acceptance requires both exact ciphertexts durably queued"
    );
    assert_ne!(pending[0].request_id, pending[1].request_id);
    let targets: std::collections::HashSet<_> = pending
        .iter()
        .map(|request| {
            let Some(wire::to_device_request::Body::Send(body)) = &request.body else {
                panic!("send")
            };
            body.recipient_device_id.clone()
        })
        .collect();
    assert_eq!(
        targets,
        peers.into_iter().map(|peer| peer.device_id).collect()
    );
    assert_eq!(
        store
            .history()
            .iter()
            .filter(|message| message.message_id == logical)
            .count(),
        1
    );
}
