#[test]
fn atomic_fanout_commits_all_ciphertexts_and_one_history_and_reopens_exactly() -> Result<()> {
    let mut pair = Pair::new()?;
    let (mut second, device) = second_bob(&pair)?;
    let keys = second.generate_prekeys(1)?;
    pair.alice.ensure_session(&device, keys.first())?;
    let peers = vec![pair.bob_device.clone(), device.clone()];
    let requests = pair
        .alice
        .prepare_fanout(ALICE, &peers, ID, "atomic fanout", 123)?;
    assert_eq!(requests.len(), 2);
    assert_ne!(requests[0].request_id, requests[1].request_id);
    assert_ne!(requests[0].body, requests[1].body);
    assert_eq!(pair.alice.pending(), requests);
    assert_eq!(pair.alice.history().len(), 1);
    assert_eq!(
        pair.bob
            .receive(
                BOB,
                &envelope(&requests[0], &pair.alice_device),
                &pair.alice_device
            )?
            .unwrap()
            .message_id,
        ID
    );
    assert_eq!(
        second
            .receive(
                BOB,
                &envelope(&requests[1], &pair.alice_device),
                &pair.alice_device
            )?
            .unwrap()
            .message_id,
        ID
    );
    drop(pair.alice);
    let mut alice = OlmStore::open(
        pair.dir.path().join("alice/store"),
        &pair.alice_identity,
        "gateway",
    )?;
    assert_eq!(alice.pending(), requests);
    assert_eq!(
        alice.prepare_fanout(ALICE, &peers, ID, "atomic fanout", 123)?,
        requests
    );
    assert_eq!(alice.history().len(), 1);
    Ok(())
}

#[test]
fn failed_second_fanout_target_changes_no_ratchet_outbox_history_or_disk() -> Result<()> {
    let mut pair = Pair::new()?;
    let (mut second, device) = second_bob(&pair)?;
    let path = pair.dir.path().join("alice/store");
    let before = std::fs::read(&path)?;
    let peers = vec![pair.bob_device.clone(), device.clone()];
    assert!(
        pair.alice
            .prepare_fanout(ALICE, &peers, ID, "no partial send", 123)
            .is_err()
    );
    assert_eq!(std::fs::read(&path)?, before);
    assert!(pair.alice.pending().is_empty());
    assert!(pair.alice.history().is_empty());
    let mut invalid = device.clone();
    invalid.bundle.as_mut().unwrap().identity_curve25519.pop();
    assert!(
        pair.alice
            .prepare_fanout(
                ALICE,
                &[pair.bob_device.clone(), invalid],
                ID,
                "no partial send",
                123
            )
            .is_err()
    );
    let keys = second.generate_prekeys(1)?;
    pair.alice.ensure_session(&device, keys.first())?;
    let requests = pair
        .alice
        .prepare_fanout(ALICE, &peers, ID, "no partial send", 123)?;
    assert_eq!(chain_index(&requests[0])?, 0);
    assert_eq!(chain_index(&requests[1])?, 0);
    Ok(())
}

#[test]
fn failed_fanout_persistence_poison_requires_reopen_without_partial_requests() -> Result<()> {
    let mut pair = Pair::new()?;
    let (mut second, device) = second_bob(&pair)?;
    let keys = second.generate_prekeys(1)?;
    pair.alice.ensure_session(&device, keys.first())?;
    let peers = vec![pair.bob_device.clone(), device];
    let parent = pair.dir.path().join("alice");
    let saved = pair.dir.path().join("alice_saved");
    std::fs::rename(&parent, &saved)?;
    std::fs::write(&parent, b"block snapshot commit")?;
    assert!(
        pair.alice
            .prepare_fanout(ALICE, &peers, ID, "all or none", 123)
            .is_err()
    );
    assert!(pair.alice.pending().is_empty());
    assert!(pair.alice.history().is_empty());
    std::fs::remove_file(&parent)?;
    std::fs::rename(&saved, &parent)?;
    assert!(
        pair.alice
            .prepare_fanout(ALICE, &peers, ID, "all or none", 123)
            .is_err()
    );
    drop(pair.alice);
    let mut alice = OlmStore::open(parent.join("store"), &pair.alice_identity, "gateway")?;
    assert!(alice.pending().is_empty());
    let requests = alice.prepare_fanout(ALICE, &peers, ID, "all or none", 123)?;
    assert!(
        requests
            .iter()
            .all(|request| chain_index(request).unwrap() == 0)
    );
    assert_eq!(alice.history().len(), 1);
    Ok(())
}

#[test]
fn fanout_reuses_confirmed_and_pending_requests_without_duplicate_history() -> Result<()> {
    let mut pair = Pair::new()?;
    let first = pair.send(ID, "same fanout")?;
    pair.alice.confirm_sent(&first.request_id)?;
    let (mut second, device) = second_bob(&pair)?;
    let keys = second.generate_prekeys(1)?;
    pair.alice.ensure_session(&device, keys.first())?;
    let peers = vec![pair.bob_device.clone(), device];
    let requests = pair
        .alice
        .prepare_fanout(ALICE, &peers, ID, "same fanout", 123)?;
    assert_eq!(requests[0], first);
    assert_eq!(pair.alice.pending(), vec![requests[1].clone()]);
    assert_eq!(pair.alice.history().len(), 1);
    let history_before = pair.alice.history();
    assert_eq!(
        pair.alice
            .prepare_fanout(ALICE, &peers, ID, "same fanout", 123)?,
        requests
    );
    // Clock checkpoints may rewrite encrypted snapshot bytes, but never request
    // UUID/body/status, ratchets or logical history on a cached retry.
    assert_eq!(pair.alice.history(), history_before);
    assert_eq!(pair.alice.pending(), vec![requests[1].clone()]);
    assert!(
        pair.alice
            .prepare_fanout(ALICE, &peers, ID, "changed fanout", 123)
            .is_err()
    );
    Ok(())
}

#[test]
fn fanout_rejects_empty_duplicate_oversized_and_cross_account_targets() -> Result<()> {
    let mut pair = Pair::new()?;
    assert!(
        pair.alice
            .prepare_fanout(ALICE, &[], ID, "bad fanout", 123)
            .is_err()
    );
    assert!(
        pair.alice
            .prepare_fanout(
                ALICE,
                &[pair.bob_device.clone(), pair.bob_device.clone()],
                ID,
                "bad fanout",
                123
            )
            .is_err()
    );
    assert!(
        pair.alice
            .prepare_fanout(
                ALICE,
                &vec![pair.bob_device.clone(); 17],
                ID,
                "bad fanout",
                123
            )
            .is_err()
    );
    let mut unrelated = pair.bob_device.clone();
    unrelated.account_id = ALICE.into();
    unrelated.device_id = identity::generate("unrelated").pubkey_hex;
    assert!(
        pair.alice
            .prepare_fanout(
                ALICE,
                &[pair.bob_device.clone(), unrelated],
                ID,
                "bad fanout",
                123
            )
            .is_err()
    );
    assert!(pair.alice.pending().is_empty());
    assert!(pair.alice.history().is_empty());
    Ok(())
}

#[cfg(unix)]
#[test]
fn every_new_store_directory_is_private_for_nested_file_paths() -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir()?;
    let identity = identity::generate("nested store");
    let path = dir.path().join("private/scoped/device/store");
    let _store = OlmStore::open(path, &identity, "gateway")?;
    for relative in ["private", "private/scoped", "private/scoped/device"] {
        assert_eq!(
            std::fs::metadata(dir.path().join(relative))?
                .permissions()
                .mode()
                & 0o777,
            0o700
        );
    }
    Ok(())
}
