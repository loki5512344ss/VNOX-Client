//! Encrypted unsent payloads, separate from the existing Olm snapshot format.
use super::{disk::Disk, identity::Identity};
use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, path::Path};
use zeroize::Zeroizing;

/// One locally pending message; acceptance removes it from the durable queue.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PendingRecord {
    pub message_id: String,
    pub recipient_account_id: String,
    pub content: String,
    pub timestamp: i64,
    pub failed: bool,
}

/// Uses the unlocked device key and gateway scope, with atomic private writes.
pub struct PendingStore {
    disk: Disk,
    drafts: Disk,
}

impl PendingStore {
    /// Open a device/node scoped queue without changing existing storage formats.
    pub fn open(path: impl AsRef<Path>, identity: &Identity, scope: &str) -> Result<Self> {
        Ok(Self {
            disk: Disk::open(path.as_ref(), identity, &format!("pending-dm:{scope}"))?,
            drafts: Disk::open(
                &path.as_ref().with_extension("drafts"),
                identity,
                &format!("draft-dm:{scope}"),
            )?,
        })
    }

    /// Read authenticated pending records; corruption is never treated as empty.
    pub fn load(&self) -> Result<Vec<PendingRecord>> {
        let Some(bytes) = self.disk.read()? else {
            return Ok(Vec::new());
        };
        let records: Vec<PendingRecord> = serde_json::from_slice(&bytes)?;
        validate(&records)?;
        Ok(records)
    }

    /// Atomically replace the queue before submitting a network command.
    pub fn save(&self, records: &[PendingRecord]) -> Result<()> {
        validate(records)?;
        self.disk
            .persist(&Zeroizing::new(serde_json::to_vec(records)?))
    }

    /// Read authenticated composer drafts keyed by canonical recipient account ID.
    pub fn load_drafts(&self) -> Result<BTreeMap<String, String>> {
        let Some(bytes) = self.drafts.read()? else {
            return Ok(BTreeMap::new());
        };
        let drafts = serde_json::from_slice(&bytes)?;
        validate_drafts(&drafts)?;
        Ok(drafts)
    }

    /// Atomically replace drafts without rewriting pending sends or Olm state.
    pub fn save_drafts(&self, drafts: &BTreeMap<String, String>) -> Result<()> {
        validate_drafts(drafts)?;
        self.drafts
            .persist(&Zeroizing::new(serde_json::to_vec(drafts)?))
    }
}

fn validate_drafts(drafts: &BTreeMap<String, String>) -> Result<()> {
    ensure!(drafts.len() <= 1024, "too many composer drafts");
    for (account, text) in drafts {
        ensure!(
            uuid::Uuid::parse_str(account)
                .is_ok_and(|id| !id.is_nil() && id.to_string() == *account),
            "invalid draft recipient"
        );
        ensure!(text.len() <= 8192, "invalid composer draft size");
    }
    Ok(())
}

fn validate(records: &[PendingRecord]) -> Result<()> {
    ensure!(records.len() <= 1024, "too many unsent messages");
    let mut ids = std::collections::HashSet::new();
    for record in records {
        ensure!(
            uuid::Uuid::parse_str(&record.message_id).is_ok() && ids.insert(&record.message_id),
            "invalid pending message ID"
        );
        ensure!(
            uuid::Uuid::parse_str(&record.recipient_account_id).is_ok(),
            "invalid pending recipient"
        );
        ensure!(
            !record.content.trim().is_empty() && record.content.len() <= 8192,
            "invalid pending message size"
        );
    }
    Ok(())
}
