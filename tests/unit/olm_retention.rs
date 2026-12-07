use super::{Action, Machine, Purpose, Request, Work};
use crate::crypto::store::OlmStore;
use crate::crypto::identity;
use crate::proto::wire;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const OWN: &str = "11111111-1111-4111-8111-111111111111";
const PEER: &str = "22222222-2222-4222-8222-222222222222";
const DAY: i64 = 86_400_000;

struct Fixture {
    directory: tempfile::TempDir,
    machine: Machine,
    request: Request,
    peer: wire::PublicDevice,
    prekey: wire::PublicPrekey,
    created: i64,
    now: Instant,
}

impl Fixture {
    #[allow(clippy::unwrap_used, reason = "test support")]
    fn new(claim: bool) -> Self {
        let directory = tempfile::tempdir().unwrap();
        let identity = identity::generate("retention");
        let mut machine =
            Machine::open(&directory.path().join("own/store"), &identity, "fixture").unwrap();
        let created = i64::try_from(
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_millis(),
        )
        .unwrap()
            + 1_000;
        machine.store.set_test_time(Some(created));
        machine.store.bind_account(OWN).unwrap();
        let peer_identity = identity::generate("retention-peer");
        let mut peer_store = OlmStore::open(
            directory.path().join("peer/store"),
            &peer_identity,
            "fixture",
        )
        .unwrap();
        peer_store.bind_account(PEER).unwrap();
        let peer = wire::PublicDevice {
            account_id: PEER.into(),
            device_id: peer_identity.pubkey_hex,
            bundle: Some(peer_store.bundle()),
        };
        let prekey = peer_store.generate_prekeys(1).unwrap().remove(0);
        let request = if claim {
            Request::Device(machine.store.pending_claim(&peer).unwrap())
        } else {
            machine.store.ensure_session(&peer, Some(&prekey)).unwrap();
            Request::Delivery(
                machine
                    .store
                    .prepare(
                        OWN,
                        &peer,
                        &uuid::Uuid::new_v4().to_string(),
                        "retained exact ciphertext",
                        1,
                    )
                    .unwrap(),
            )
        };
        let now = Instant::now();
        machine.account = Some(OWN.into());
        machine.ready = true;
        machine.next_poll = now + Duration::from_secs(3600);
        machine.next_refill = now + Duration::from_secs(3600);
        Self {
            directory,
            machine,
            request,
            peer,
            prekey,
            created,
            now,
        }
    }

    fn queue(&mut self) {
        let purpose = match &self.request {
            Request::Device(_) => Purpose::Claim {
                peer: self.peer.clone(),
                fanout: None,
            },
            Request::Delivery(_) => Purpose::Send,
        };
        self.machine.work.push_back(Work {
            request: self.request.clone(),
            purpose,
        });
    }

    fn expire(&mut self) {
        // Only the wall clock is frozen: observe_time keeps advancing monotonically
        // while peer crypto is built, so request created_at can exceed self.created.
        // Use eight days, as in e2ee_review, rather than seven days plus one ms.
        self.machine
            .store
            .set_test_time(Some(self.created + 8 * DAY));
    }

    fn assert_stopped_and_retained(&mut self) {
        assert!(!self.machine.is_ready());
        assert!(self.machine.pending.is_none());
        assert!(self.machine.work.is_empty());
        assert!(self.directory.path().join("own/store").is_file());
        // Clock rollback must not resurrect this uncertain operation.
        self.machine.store.set_test_time(Some(self.created));
        assert!(self.machine.store.check_retry(self.request.id()).is_err());
    }
}

#[test]
fn queued_claims_and_sends_expire_before_first_dispatch_without_resetting_age() {
    for claim in [false, true] {
        let mut fixture = Fixture::new(claim);
        fixture.queue();
        fixture.expire();
        assert!(fixture.machine.tick(fixture.now).is_err());
        fixture.assert_stopped_and_retained();
    }
}

#[test]
fn new_send_can_stop_on_expired_cached_retry_without_accepting_its_draft() {
    for claim in [false, true] {
        let mut fixture = Fixture::new(claim);
        fixture.queue();
        fixture.expire();
        let id = uuid::Uuid::new_v4().to_string();
        assert!(
            fixture
                .machine
                .send(PEER, &id, "keep rejected draft", 2, fixture.now)
                .is_err()
        );
        assert!(
            fixture
                .machine
                .store
                .history()
                .iter()
                .all(|message| message.message_id != id)
        );
        fixture.assert_stopped_and_retained();
    }
}

#[test]
fn poisoned_store_cannot_advertise_ready_for_send_rejection() {
    let mut fixture = Fixture::new(false);
    let own = fixture.directory.path().join("own");
    std::fs::rename(&own, fixture.directory.path().join("saved-own")).unwrap();
    std::fs::write(&own, b"block durable snapshot").unwrap();
    assert!(fixture.machine.store.generate_prekeys(1).is_err());
    assert!(fixture.machine.store.is_poisoned());
    assert!(!fixture.machine.is_ready());
}

#[test]
fn outstanding_claims_and_sends_cannot_timeout_retry_beyond_persisted_seven_days() {
    for claim in [false, true] {
        let mut fixture = Fixture::new(claim);
        fixture.queue();
        assert!(
            fixture
                .machine
                .tick(fixture.now)
                .unwrap()
                .iter()
                .any(|action| matches!(action, Action::Request(_)))
        );
        fixture
            .machine
            .tick(fixture.now + Duration::from_secs(11))
            .unwrap();
        fixture.expire();
        assert!(
            fixture
                .machine
                .tick(fixture.now + Duration::from_secs(30))
                .is_err()
        );
        fixture.assert_stopped_and_retained();
    }
}

#[test]
fn cached_recovery_window_is_revalidated_after_loading_eligible_records() {
    for claim in [false, true] {
        let mut fixture = Fixture::new(claim);
        fixture.machine.recover();
        assert_eq!(fixture.machine.work.len(), 1);
        fixture.expire();
        if claim {
            let actions = fixture.machine.tick(fixture.now).unwrap();
            let id = actions
                .iter()
                .find_map(|action| match action {
                    Action::Request(Request::Device(request)) => Some(request.request_id.clone()),
                    _ => None,
                })
                .unwrap();
            assert!(
                fixture
                    .machine
                    .device_result(
                        wire::DeviceResult {
                            request_id: id,
                            outcome: Some(wire::device_result::Outcome::Result(
                                wire::DeviceReply {
                                    body: Some(wire::device_reply::Body::List(
                                        wire::DeviceListReply {
                                            devices: vec![fixture.peer.clone()]
                                        }
                                    )),
                                }
                            )),
                        },
                        fixture.now
                    )
                    .is_err()
            );
            // The driver stops on errors after consuming the correlated directory.
            fixture.machine.stop();
        } else {
            assert!(fixture.machine.tick(fixture.now).is_err());
        }
        fixture.assert_stopped_and_retained();
    }
}

#[test]
fn transport_guard_rechecks_after_lifecycle_has_already_emitted_request() {
    for claim in [false, true] {
        let mut fixture = Fixture::new(claim);
        fixture.queue();
        let actions = fixture.machine.tick(fixture.now).unwrap();
        let request = actions
            .into_iter()
            .find_map(|action| {
                if let Action::Request(request) = action {
                    Some(request)
                } else {
                    None
                }
            })
            .unwrap();
        fixture.expire();
        assert!(fixture.machine.check_transmission(&request).is_err());
        fixture.assert_stopped_and_retained();
    }
}

#[test]
fn recovery_refills_claim_windows_beyond_sixty_four_without_truncation() {
    let mut fixture = Fixture::new(true);
    let mut peers = std::collections::HashMap::new();
    peers.insert(
        fixture.peer.device_id.clone(),
        (fixture.peer.clone(), fixture.prekey.clone()),
    );
    for index in 1..70 {
        let identity = identity::generate("claim-window-peer");
        let mut store = OlmStore::open(
            fixture.directory.path().join(format!("peer-{index}/store")),
            &identity,
            "fixture",
        )
        .unwrap();
        store.bind_account(PEER).unwrap();
        let peer = wire::PublicDevice {
            account_id: PEER.into(),
            device_id: identity.pubkey_hex,
            bundle: Some(store.bundle()),
        };
        fixture.machine.store.pending_claim(&peer).unwrap();
        peers.insert(
            peer.device_id.clone(),
            (peer, store.generate_prekeys(1).unwrap().remove(0)),
        );
    }
    let expected: std::collections::HashSet<_> = fixture
        .machine
        .store
        .claims()
        .into_iter()
        .map(|claim| claim.request_id)
        .collect();
    assert_eq!(expected.len(), 70);
    let mut actual = std::collections::HashSet::new();
    let mut actions = fixture.machine.tick(fixture.now).unwrap();
    for _ in 0..140 {
        let request = actions
            .into_iter()
            .find_map(|action| match action {
                Action::Request(Request::Device(request)) => Some(request),
                _ => None,
            })
            .expect("recovery must keep dispatching until every claim is consumed");
        let reply = match request.body.as_ref().unwrap() {
            wire::device_request::Body::List(_) => {
                let pending = fixture.machine.pending.as_ref().unwrap();
                let Purpose::Recover(claim) = &pending.work.purpose else {
                    panic!("recover")
                };
                let Some(wire::device_request::Body::ClaimPrekey(target)) = &claim.body else {
                    panic!("claim")
                };
                wire::device_reply::Body::List(wire::DeviceListReply {
                    devices: vec![peers[&target.device_id].0.clone()],
                })
            }
            wire::device_request::Body::ClaimPrekey(target) => {
                assert!(actual.insert(request.request_id.clone()));
                let (peer, key) = &peers[&target.device_id];
                wire::device_reply::Body::ClaimPrekey(wire::DeviceClaimPrekeyReply {
                    device: Some(peer.clone()),
                    prekey: Some(key.clone()),
                })
            }
            _ => panic!("unexpected request"),
        };
        actions = fixture
            .machine
            .device_result(
                wire::DeviceResult {
                    request_id: request.request_id,
                    outcome: Some(wire::device_result::Outcome::Result(wire::DeviceReply {
                        body: Some(reply),
                    })),
                },
                fixture.now,
            )
            .unwrap();
    }
    assert_eq!(actual, expected);
    assert!(fixture.machine.store.claims().is_empty());
    assert!(fixture.machine.work.is_empty());
}

#[test]
fn failed_last_device_preparation_emits_no_acceptance_or_partial_ciphertext() {
    let mut fixture = Fixture::new(false);
    fixture
        .machine
        .store
        .confirm_sent(fixture.request.id())
        .unwrap();
    let identity = identity::generate("invalid-last-device");
    let mut store = OlmStore::open(
        fixture.directory.path().join("last/store"),
        &identity,
        "fixture",
    )
    .unwrap();
    store.bind_account(PEER).unwrap();
    let peer = wire::PublicDevice {
        account_id: PEER.into(),
        device_id: identity.pubkey_hex,
        bundle: Some(store.bundle()),
    };
    let logical = uuid::Uuid::new_v4().to_string();
    let actions = fixture
        .machine
        .send(PEER, &logical, "keep this unaccepted draft", 2, fixture.now)
        .unwrap();
    let directory = actions
        .into_iter()
        .find_map(|action| match action {
            Action::Request(Request::Device(request)) => Some(request),
            _ => None,
        })
        .unwrap();
    let actions = fixture
        .machine
        .device_result(
            wire::DeviceResult {
                request_id: directory.request_id,
                outcome: Some(wire::device_result::Outcome::Result(wire::DeviceReply {
                    body: Some(wire::device_reply::Body::List(wire::DeviceListReply {
                        devices: vec![fixture.peer.clone(), peer.clone()],
                    })),
                })),
            },
            fixture.now,
        )
        .unwrap();
    assert!(
        !actions
            .iter()
            .any(|action| matches!(action, Action::Message(_)))
    );
    let claim = actions
        .into_iter()
        .find_map(|action| match action {
            Action::Request(Request::Device(request)) => Some(request),
            _ => None,
        })
        .unwrap();
    assert!(
        fixture
            .machine
            .device_result(
                wire::DeviceResult {
                    request_id: claim.request_id,
                    outcome: Some(wire::device_result::Outcome::Result(wire::DeviceReply {
                        body: Some(wire::device_reply::Body::ClaimPrekey(
                            wire::DeviceClaimPrekeyReply {
                                device: Some(peer),
                                prekey: Some(wire::PublicPrekey {
                                    key_id: "1".into(),
                                    key: vec![]
                                }),
                            }
                        )),
                    })),
                },
                fixture.now
            )
            .is_err()
    );
    assert!(fixture.machine.store.pending().is_empty());
    assert!(
        fixture
            .machine
            .store
            .history()
            .iter()
            .all(|message| message.message_id != logical)
    );
}
