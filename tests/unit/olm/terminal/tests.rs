//! Terminal failure accounting must survive taking a response and failed commits.
#![allow(
    clippy::unwrap_used,
    reason = "Test fixtures fail immediately when setup or asserted invariants are invalid."
)]
use super::{Action, Machine, Request};
use crate::{
    crypto::{identity, store::OlmStore},
    proto::types::OlmSendFailure,
};
use std::time::{Duration, Instant};

#[path = "../transmission_contract/tests.rs"]
mod transmission_contract;

const OWN: &str = "11111111-1111-4111-8111-111111111111";
const PEER: &str = "22222222-2222-4222-8222-222222222222";

fn response(
    request: crate::proto::devices::DeviceRequest,
    body: crate::proto::devices::device_reply::Body,
) -> crate::proto::devices::DeviceResult {
    crate::proto::devices::DeviceResult {
        request_id: request.request_id,
        outcome: Some(crate::proto::devices::device_result::Outcome::Result(
            crate::proto::devices::DeviceReply { body: Some(body) },
        )),
    }
}

fn device(actions: Vec<Action>) -> crate::proto::devices::DeviceRequest {
    actions
        .into_iter()
        .find_map(|action| match action {
            Action::Request(Request::Device(request)) => Some(request),
            _ => None,
        })
        .unwrap()
}

fn fixture() -> (
    tempfile::TempDir,
    Machine,
    crate::proto::devices::PublicDevice,
    crate::proto::devices::PublicPrekey,
    Instant,
) {
    let directory = tempfile::tempdir().unwrap();
    let mut machine = Machine::open(
        &directory.path().join("own/store"),
        &identity::generate("owner"),
        "fixture",
    )
    .unwrap();
    machine.store.bind_account(OWN).unwrap();
    machine.account = Some(OWN.into());
    machine.ready = true;
    let now = Instant::now();
    machine.next_poll = now + Duration::from_secs(3600);
    machine.next_refill = now + Duration::from_secs(3600);
    let peer_identity = identity::generate("peer");
    let mut peer_store = OlmStore::open(
        directory.path().join("peer/store"),
        &peer_identity,
        "fixture",
    )
    .unwrap();
    peer_store.bind_account(PEER).unwrap();
    let peer = crate::proto::devices::PublicDevice {
        account_id: PEER.into(),
        device_id: peer_identity.pubkey_hex,
        bundle: Some(peer_store.bundle()),
    };
    let prekey = peer_store.generate_prekeys(1).unwrap().remove(0);
    (directory, machine, peer, prekey, now)
}

fn block_commit(directory: &tempfile::TempDir) {
    std::fs::rename(
        directory.path().join("own"),
        directory.path().join("saved-own"),
    )
    .unwrap();
    std::fs::write(directory.path().join("own"), b"block atomic persistence").unwrap();
}

fn assert_failed(actions: &[Action], ids: &[String]) {
    for id in ids {
        assert_eq!(actions.iter().filter(|action| matches!(action, Action::Failed { account, id: failed, reason: OlmSendFailure::StorageUnavailable } if account == PEER && failed == id)).count(), 1, "exactly one terminal failure for {id}");
    }
}

#[test]
fn terminal_persistence_failure_keeps_active_directory_and_claim_jobs_identifiable() {
    for stage in ["pending_claim", "ensure_session", "prepare_fanout"] {
        let (directory, mut machine, peer, prekey, now) = fixture();
        if stage == "prepare_fanout" {
            machine.store.ensure_session(&peer, Some(&prekey)).unwrap();
        }
        let ids = [
            uuid::Uuid::new_v4().to_string(),
            uuid::Uuid::new_v4().to_string(),
        ];
        let request = device(
            machine
                .send(PEER, &ids[0], "active original", 1, now)
                .unwrap(),
        );
        machine
            .send(PEER, &ids[1], "queued original", 2, now)
            .unwrap();
        let list = crate::proto::devices::device_reply::Body::List(
            crate::proto::devices::DeviceListReply {
                devices: vec![peer.clone()],
            },
        );
        let (request, body) = if stage == "ensure_session" {
            let request = device(machine.device_result(response(request, list), now).unwrap());
            (
                request,
                crate::proto::devices::device_reply::Body::ClaimPrekey(
                    crate::proto::devices::DeviceClaimPrekeyReply {
                        device: Some(peer),
                        prekey: Some(prekey),
                    },
                ),
            )
        } else {
            (request, list)
        };
        block_commit(&directory);
        assert!(
            machine.device_result(response(request, body), now).is_err(),
            "{stage} must exercise the real commit failure"
        );
        assert!(machine.store.is_poisoned());
        assert_failed(
            &machine.failed_jobs(OlmSendFailure::StorageUnavailable),
            &ids,
        );
        machine.stop();
        assert_failed(
            &machine.failed_jobs(OlmSendFailure::StorageUnavailable),
            &ids,
        );
        assert!(machine.store.pending().is_empty(), "no partial ciphertext");
        assert!(
            machine.store.history().is_empty(),
            "no false history acceptance"
        );
    }
}

#[test]
fn terminal_refill_failure_reports_queued_and_prepared_sends_before_stopping() {
    let (directory, mut machine, peer, prekey, now) = fixture();
    machine.store.ensure_session(&peer, Some(&prekey)).unwrap();
    let ids = [
        uuid::Uuid::new_v4().to_string(),
        uuid::Uuid::new_v4().to_string(),
    ];
    machine
        .store
        .prepare(OWN, &peer, &ids[0], "prepared original", 1)
        .unwrap();
    machine.next_refill = now;
    let request = device(
        machine
            .send(PEER, &ids[1], "queued original", 2, now)
            .unwrap(),
    );
    let original = machine.store.pending();
    let snapshot = std::fs::read(directory.path().join("own/store")).unwrap();
    block_commit(&directory);
    let actions = machine
        .device_result(
            response(
                request,
                crate::proto::devices::device_reply::Body::PrekeyCount(
                    crate::proto::devices::DevicePrekeyCountReply { available: 0 },
                ),
            ),
            now,
        )
        .unwrap();
    assert_failed(&actions, &ids);
    assert!(
        actions
            .iter()
            .any(|action| matches!(action, Action::Unavailable))
    );
    assert!(!machine.is_ready());
    // pending() deliberately hides operations on a poisoned store; verify the
    // retained snapshot and metadata instead of interpreting retry eligibility.
    assert_eq!(
        std::fs::read(directory.path().join("saved-own/store")).unwrap(),
        snapshot
    );
    for request in original {
        assert!(
            machine
                .store
                .message_for_request(&request.request_id)
                .is_some()
        );
    }
}

#[test]
fn terminal_failure_includes_all_retained_ciphertexts_and_deduplicates_fanout() {
    let (_directory, mut machine, peer, prekey, now) = fixture();
    machine.store.ensure_session(&peer, Some(&prekey)).unwrap();
    let ids = [
        uuid::Uuid::new_v4().to_string(),
        uuid::Uuid::new_v4().to_string(),
    ];
    for id in &ids {
        machine
            .store
            .prepare(OWN, &peer, id, "exact uncertain ciphertext", 1)
            .unwrap();
    }
    let original = machine.store.pending();
    machine.tick(now).unwrap();
    assert_failed(
        &machine.failed_jobs(OlmSendFailure::StorageUnavailable),
        &ids,
    );
    machine.stop();
    assert_eq!(
        machine.store.pending(),
        original,
        "terminal reporting cannot regenerate or discard ciphertext"
    );
}

#[test]
fn terminal_final_transmission_check_retains_durable_and_queued_message_failures() {
    let (directory, mut machine, peer, prekey, now) = fixture();
    machine.store.ensure_session(&peer, Some(&prekey)).unwrap();
    let ids = [
        uuid::Uuid::new_v4().to_string(),
        uuid::Uuid::new_v4().to_string(),
    ];
    let directory_request = device(
        machine
            .send(PEER, &ids[0], "durable original", 1, now)
            .unwrap(),
    );
    machine
        .send(PEER, &ids[1], "queued original", 2, now)
        .unwrap();
    let actions = machine
        .device_result(
            response(
                directory_request,
                crate::proto::devices::device_reply::Body::List(
                    crate::proto::devices::DeviceListReply {
                        devices: vec![peer],
                    },
                ),
            ),
            now,
        )
        .unwrap();
    let request = actions
        .into_iter()
        .find_map(|action| match action {
            Action::Request(request @ Request::Delivery(_)) => Some(request),
            _ => None,
        })
        .expect("scheduler must produce the durable send before fault injection");
    assert!(
        matches!(&request, Request::Delivery(request) if matches!(request.body, Some(crate::proto::devices::to_device_request::Body::Send(_))))
    );
    let snapshot = std::fs::read(directory.path().join("own/store")).unwrap();
    // The scheduler check already succeeded. Roll back only the final check's
    // clock so this cannot accidentally exercise an earlier scheduler failure.
    machine.store.set_test_time(Some(0));
    assert!(machine.check_transmission(&request).is_err());
    assert!(!machine.is_ready());
    let failures = machine.failed_jobs(OlmSendFailure::StorageUnavailable);
    assert_eq!(failures.len(), 2);
    assert_failed(&failures, &ids);
    assert!(machine.tick(now).unwrap().is_empty());
    assert_failed(
        &machine.failed_jobs(OlmSendFailure::StorageUnavailable),
        &ids,
    );
    assert_eq!(
        std::fs::read(directory.path().join("own/store")).unwrap(),
        snapshot,
        "terminal accounting must preserve the original uncertain ciphertext"
    );
}
