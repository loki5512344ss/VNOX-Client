//! Compiled as a child of the real store module, with per-instance test hooks.

use super::super::disk::SyncPoint;
use super::state::clock::now;
use super::*;
use crate::crypto::identity::Identity;
use anyhow::Result;
use std::path::Path;

const ALICE: &str = "00000000-0000-4000-8000-000000000001";
const BOB: &str = "00000000-0000-4000-8000-000000000002";
const ID: &str = "00000000-0000-4000-8000-000000000003";

fn device(store: &OlmStore, account: &str) -> crate::proto::devices::PublicDevice {
    crate::proto::devices::PublicDevice {
        account_id: account.into(),
        device_id: store.state.device_id.clone(),
        bundle: Some(store.bundle()),
    }
}

#[test]
fn post_rename_send_requires_successful_file_and_directory_recovery() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let identity = crate::crypto::identity::generate("alice recovery");
    let path = dir.path().join("alice/store");
    let mut alice = OlmStore::open(&path, &identity, "gateway")?;
    alice.bind_account(ALICE)?;
    let mut bob = OlmStore::open(
        dir.path().join("bob/store"),
        &crate::crypto::identity::generate("bob recovery"),
        "gateway",
    )?;
    bob.bind_account(BOB)?;
    let peer = device(&bob, BOB);
    alice.ensure_session(&peer, bob.generate_prekeys(1)?.first())?;
    alice.disk.fault.set(Some(SyncPoint::AfterRename));
    assert!(
        alice
            .prepare(ALICE, &peer, ID, "ambiguous send", 123)
            .is_err()
    );
    assert!(alice.disk.poisoned.get());
    assert!(alice.pending().is_empty());
    drop(alice);
    for point in [SyncPoint::RecoveryFile, SyncPoint::RecoveryDirectory] {
        let disk = Disk::open(&path, &identity, "gateway")?;
        disk.fault.set(Some(point));
        assert!(
            OlmStore::open_disk(disk, &identity).is_err(),
            "reopen must fail closed at {point:?}"
        );
    }
    let mut alice = OlmStore::open(&path, &identity, "gateway")?;
    let requests = alice.pending();
    assert_eq!(requests.len(), 1);
    assert_eq!(
        alice.prepare(ALICE, &peer, ID, "ambiguous send", 123)?,
        requests[0]
    );
    Ok(())
}

#[test]
fn post_rename_inbox_cannot_ack_duplicate_until_recovery_barrier_succeeds() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let identity = crate::crypto::identity::generate("bob inbox recovery");
    let path = dir.path().join("bob/store");
    let mut bob = OlmStore::open(&path, &identity, "gateway")?;
    bob.bind_account(BOB)?;
    let mut alice = OlmStore::open(
        dir.path().join("alice/store"),
        &crate::crypto::identity::generate("alice inbox recovery"),
        "gateway",
    )?;
    alice.bind_account(ALICE)?;
    let peer = device(&bob, BOB);
    let sender = device(&alice, ALICE);
    alice.ensure_session(&peer, bob.generate_prekeys(1)?.first())?;
    let request = alice.prepare(ALICE, &peer, ID, "ambiguous inbox", 123)?;
    let Some(crate::proto::devices::to_device_request::Body::Send(send)) = request.body else {
        panic!("send required")
    };
    let envelope = crate::proto::devices::ToDeviceEnvelope {
        delivery_id: uuid::Uuid::new_v4().to_string(),
        sender_account_id: ALICE.into(),
        sender_device_id: sender.device_id.clone(),
        sender_key: sender.bundle.as_ref().unwrap().identity_curve25519.clone(),
        algorithm: send.algorithm,
        message_type: send.message_type,
        ciphertext: send.ciphertext,
        ..Default::default()
    };
    bob.disk.fault.set(Some(SyncPoint::AfterRename));
    assert!(bob.receive(BOB, &envelope, &sender).is_err());
    drop(bob);
    let disk = Disk::open(&path, &identity, "gateway")?;
    disk.fault.set(Some(SyncPoint::RecoveryDirectory));
    assert!(OlmStore::open_disk(disk, &identity).is_err());
    let mut bob = OlmStore::open(&path, &identity, "gateway")?;
    assert!(bob.receive(BOB, &envelope, &sender)?.is_none());
    assert_eq!(bob.history().len(), 1);
    Ok(())
}

#[cfg(windows)]
#[test]
fn windows_nested_store_replaces_and_reopens_with_writer_lock() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let identity = crate::crypto::identity::generate("windows durable store");
    let path = dir.path().join("new/scoped/device/store");
    let mut store = OlmStore::open(&path, &identity, "gateway")?;
    store.bind_account(ALICE)?;
    let keys = store.generate_prekeys(2)?;
    let bundle = store.bundle();
    assert!(OlmStore::open(&path, &identity, "gateway").is_err());
    drop(store);
    let mut reopened = OlmStore::open(&path, &identity, "gateway")?;
    assert_eq!(reopened.bundle(), bundle);
    assert!(
        reopened.generate_prekeys(1)?[0].key_id.parse::<u64>()? > keys[1].key_id.parse::<u64>()?
    );
    Ok(())
}

const DAY: i64 = 86_400_000;

fn test_clock(wall: i64, elapsed: u64) -> Clock {
    let clock = Clock::new();
    clock.wall_override.set(Some(wall));
    clock.elapsed_override.set(Some(elapsed));
    clock
}

fn retry_store(
    dir: &Path,
    identity: &Identity,
    wall: i64,
) -> Result<(OlmStore, crate::proto::devices::PublicDevice)> {
    let disk = Disk::open(&dir.join("alice/store"), identity, "gateway")?;
    let mut store = OlmStore::open_clock(disk, identity, test_clock(wall, 0))?;
    store.bind_account(ALICE)?;
    let mut bob = OlmStore::open(
        dir.join("bob/store"),
        &crate::crypto::identity::generate("clock peer"),
        "gateway",
    )?;
    bob.bind_account(BOB)?;
    let peer = device(&bob, BOB);
    store.pending_claim(&peer)?;
    // A second independently generated device supplies the outbound send session,
    // so the pending claim remains outstanding alongside an unconfirmed send.
    let mut other = OlmStore::open(
        dir.join("other/store"),
        &crate::crypto::identity::generate("clock send peer"),
        "gateway",
    )?;
    other.bind_account(BOB)?;
    let send_peer = device(&other, BOB);
    store.ensure_session(&send_peer, other.generate_prekeys(1)?.first())?;
    store.prepare(ALICE, &send_peer, ID, "retry age", 123)?;
    Ok((store, send_peer))
}

#[test]
fn observed_expiry_cannot_resurrect_on_clock_rollback_in_same_handle() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let identity = crate::crypto::identity::generate("rollback");
    let start = now()?;
    let (mut store, _) = retry_store(dir.path(), &identity, start)?;
    assert_eq!(store.pending().len(), 1);
    assert_eq!(store.claims().len(), 1);
    store.set_test_time(Some(start + 8 * DAY));
    assert!(store.pending().is_empty());
    assert!(store.claims().is_empty());
    store.set_test_time(Some(start + 6 * DAY));
    assert!(store.pending().is_empty(), "expired send resurrected");
    assert!(store.claims().is_empty(), "expired claim resurrected");
    Ok(())
}

#[test]
fn observed_expiry_survives_reopen_and_refuses_rolled_back_clock() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let identity = crate::crypto::identity::generate("reopen rollback");
    let start = now()?;
    let (mut store, _) = retry_store(dir.path(), &identity, start)?;
    store.set_test_time(Some(start + 8 * DAY));
    assert!(store.pending().is_empty());
    assert!(store.claims().is_empty());
    drop(store);
    let path = dir.path().join("alice/store");
    let disk = Disk::open(&path, &identity, "gateway")?;
    assert!(
        OlmStore::open_clock(disk, &identity, test_clock(start + 6 * DAY, 0)).is_err(),
        "reopen forgot observed expiry"
    );
    let disk = Disk::open(&path, &identity, "gateway")?;
    let store = OlmStore::open_clock(disk, &identity, test_clock(start + 8 * DAY + 1, 0))?;
    assert!(store.pending().is_empty());
    assert!(store.claims().is_empty());
    Ok(())
}

#[test]
fn frozen_wall_clock_cannot_extend_retry_past_monotonic_seven_days() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let identity = crate::crypto::identity::generate("monotonic expiry");
    let start = now()?;
    let (store, _) = retry_store(dir.path(), &identity, start)?;
    store
        .clock
        .elapsed_override
        .set(Some(u64::try_from(8 * DAY)?));
    assert!(
        store.pending().is_empty(),
        "wall clock freeze extended send lifetime"
    );
    assert!(
        store.claims().is_empty(),
        "wall clock freeze extended claim lifetime"
    );
    Ok(())
}

#[test]
fn transmission_guard_checks_original_send_and_claim_without_refreshing_requests() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let identity = crate::crypto::identity::generate("cached retry guard");
    let start = now()?;
    let (mut store, _) = retry_store(dir.path(), &identity, start)?;
    let send = store.pending()[0].clone();
    let claim = store.claims()[0].clone();
    store.check_retry(&send.request_id)?;
    store.check_retry(&claim.request_id)?;
    assert!(!store.is_poisoned());
    assert!(
        store
            .check_retry(&uuid::Uuid::new_v4().to_string())
            .is_err()
    );
    store.set_test_time(Some(start + 6 * DAY));
    store.check_retry(&send.request_id)?;
    store.check_retry(&claim.request_id)?;
    assert_eq!(store.pending(), vec![send.clone()]);
    assert_eq!(store.claims(), vec![claim.clone()]);
    store.set_test_time(Some(start + 8 * DAY));
    assert!(store.check_retry(&send.request_id).is_err());
    assert!(store.check_retry(&claim.request_id).is_err());
    drop(store);
    let disk = Disk::open(&dir.path().join("alice/store"), &identity, "gateway")?;
    assert!(OlmStore::open_clock(disk, &identity, test_clock(start + 6 * DAY, 0)).is_err());
    Ok(())
}

#[test]
fn retry_checkpoint_failure_poison_is_distinct_from_ordinary_validation_error() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let identity = crate::crypto::identity::generate("guard poison");
    let start = now()?;
    let (mut store, _) = retry_store(dir.path(), &identity, start)?;
    let send = store.pending()[0].clone();
    assert!(store.check_retry("invalid request").is_err());
    assert!(!store.is_poisoned());
    store.set_test_time(Some(start + DAY));
    store.disk.fault.set(Some(SyncPoint::AfterRename));
    assert!(store.check_retry(&send.request_id).is_err());
    assert!(store.is_poisoned());
    assert!(store.pending().is_empty());
    assert!(store.claims().is_empty());
    Ok(())
}

#[test]
fn cached_fanout_replay_changes_only_durable_clock_metadata() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let identity = crate::crypto::identity::generate("metadata checkpoint");
    let start = now()?;
    let (mut store, peer) = retry_store(dir.path(), &identity, start)?;
    let request = store.pending()[0].clone();
    let mut before = serde_json::to_value(&store.state)?;
    before.as_object_mut().unwrap().remove("retry_high_water");
    store.set_test_time(Some(start + DAY));
    assert_eq!(store.prepare(ALICE, &peer, ID, "retry age", 123)?, request);
    let bytes = store.disk.read()?.unwrap();
    let mut after: serde_json::Value = serde_json::from_slice(&bytes)?;
    assert!(after["retry_high_water"].as_i64().unwrap() >= start + DAY);
    after.as_object_mut().unwrap().remove("retry_high_water");
    assert_eq!(
        before, after,
        "cached replay changed non-clock snapshot state"
    );
    Ok(())
}
