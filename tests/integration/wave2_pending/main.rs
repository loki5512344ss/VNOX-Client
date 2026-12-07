//! Unsent DM payloads must survive process restart without leaking plaintext.
use anyhow::Result;
use std::collections::BTreeMap;
use vnox_client::crypto::identity;
use vnox_client::crypto::pending::{PendingRecord, PendingStore};

fn records() -> Vec<PendingRecord> {
    vec![
        PendingRecord {
            message_id: "33333333-3333-4333-8333-333333333333".into(),
            recipient_account_id: "22222222-2222-4222-8222-222222222222".into(),
            content: "private pending payload: Привет, Миша".into(),
            timestamp: 1_234,
            failed: false,
        },
        PendingRecord {
            message_id: "44444444-4444-4444-8444-444444444444".into(),
            recipient_account_id: "22222222-2222-4222-8222-222222222222".into(),
            content: "a separately failed message".into(),
            timestamp: 1_235,
            failed: true,
        },
    ]
}

#[test]
fn wave2_pending_reopen_preserves_ids_order_content_and_failure_state() -> Result<()> {
    let root = tempfile::tempdir()?;
    let path = root.path().join("pending.olm");
    let own = identity::generate("pending sender");
    let expected = records();
    {
        let store = PendingStore::open(&path, &own, "one.example:7600")?;
        store.save(&expected)?;
    }
    let reopened = PendingStore::open(&path, &own, "one.example:7600")?;
    assert_eq!(reopened.load()?, expected);
    Ok(())
}

#[test]
fn wave2_pending_ciphertext_cannot_be_opened_with_another_scope_or_identity() -> Result<()> {
    let root = tempfile::tempdir()?;
    let path = root.path().join("pending.olm");
    let own = identity::generate("pending sender");
    PendingStore::open(&path, &own, "one.example:7600")?.save(&records())?;
    let other = identity::generate("different account");
    for (who, scope) in [(&own, "two.example:7600"), (&other, "one.example:7600")] {
        let result = PendingStore::open(&path, who, scope).and_then(|store| store.load());
        assert!(
            result.is_err(),
            "pending messages must remain identity/node scoped"
        );
    }
    assert_eq!(
        PendingStore::open(&path, &own, "one.example:7600")?.load()?,
        records()
    );
    Ok(())
}

#[test]
fn wave2_pending_snapshot_never_contains_message_plaintext() -> Result<()> {
    let root = tempfile::tempdir()?;
    let path = root.path().join("pending.olm");
    let own = identity::generate("pending sender");
    let payloads = records();
    PendingStore::open(&path, &own, "one.example:7600")?.save(&payloads)?;
    let bytes = std::fs::read(&path)?;
    for record in payloads {
        assert!(
            !bytes
                .windows(record.content.len())
                .any(|part| part == record.content.as_bytes()),
            "plaintext DM payload was persisted unencrypted"
        );
    }
    Ok(())
}

#[test]
fn wave2_pending_successful_send_removal_survives_a_second_restart() -> Result<()> {
    let root = tempfile::tempdir()?;
    let path = root.path().join("pending.olm");
    let own = identity::generate("pending sender");
    let all = records();
    PendingStore::open(&path, &own, "one.example:7600")?.save(&all)?;
    PendingStore::open(&path, &own, "one.example:7600")?.save(&all[1..])?;
    assert_eq!(
        PendingStore::open(&path, &own, "one.example:7600")?.load()?,
        vec![all[1].clone()]
    );
    PendingStore::open(&path, &own, "one.example:7600")?.save(&[])?;
    assert!(
        PendingStore::open(&path, &own, "one.example:7600")?
            .load()?
            .is_empty()
    );
    Ok(())
}

#[test]
fn wave2_composer_drafts_reopen_encrypted_and_reject_wrong_identity_or_scope() -> Result<()> {
    let root = tempfile::tempdir()?;
    let path = root.path().join("pending.olm");
    let own = identity::generate("draft owner");
    let drafts = BTreeMap::from([
        (
            "22222222-2222-4222-8222-222222222222".into(),
            "Неотправленный черновик: Привет, Миша".into(),
        ),
        (
            "55555555-5555-4555-8555-555555555555".into(),
            "another private composer draft".into(),
        ),
    ]);
    let store = PendingStore::open(&path, &own, "one.example:7600")?;
    store.save(&records())?;
    let queue_before = std::fs::read(&path)?;
    store.save_drafts(&drafts)?;
    drop(store);
    assert_eq!(
        PendingStore::open(&path, &own, "one.example:7600")?.load_drafts()?,
        drafts
    );
    assert_eq!(
        std::fs::read(&path)?,
        queue_before,
        "draft writes must not rewrite the pending queue"
    );
    let ciphertext = std::fs::read(path.with_extension("drafts"))?;
    for text in drafts.values() {
        assert!(
            !ciphertext
                .windows(text.len())
                .any(|bytes| bytes == text.as_bytes()),
            "composer plaintext leaked to disk"
        );
    }
    let other = identity::generate("another draft owner");
    for (who, scope) in [(&own, "two.example:7600"), (&other, "one.example:7600")] {
        assert!(
            PendingStore::open(&path, who, scope)
                .and_then(|store| store.load_drafts())
                .is_err()
        );
    }
    assert_eq!(
        PendingStore::open(&path, &own, "one.example:7600")?.load_drafts()?,
        drafts
    );
    Ok(())
}

#[test]
fn wave2_empty_composer_draft_snapshot_survives_restart_without_resurrection() -> Result<()> {
    let root = tempfile::tempdir()?;
    let path = root.path().join("pending.olm");
    let own = identity::generate("draft owner");
    let store = PendingStore::open(&path, &own, "one.example:7600")?;
    assert!(store.load_drafts()?.is_empty());
    store.save(&records())?;
    store.save_drafts(&BTreeMap::from([(
        "22222222-2222-4222-8222-222222222222".into(),
        "Сохранённый черновик".into(),
    )]))?;
    drop(store);
    let reopened = PendingStore::open(&path, &own, "one.example:7600")?;
    assert_eq!(reopened.load_drafts()?.len(), 1);
    reopened.save_drafts(&BTreeMap::new())?;
    drop(reopened);
    let reopened = PendingStore::open(&path, &own, "one.example:7600")?;
    assert!(reopened.load_drafts()?.is_empty());
    assert_eq!(
        reopened.load()?,
        records(),
        "clearing drafts must preserve pending sends"
    );
    Ok(())
}
