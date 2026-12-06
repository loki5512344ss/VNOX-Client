//! Opening, validating and committing encrypted store snapshots.

use super::super::{MAX_PEERS, MAX_SESSIONS, OlmStore};
use super::{
    clock::Clock,
    records::{Snapshot, copy},
};
use crate::{
    crypto::{disk::Disk, identity::Identity},
    proto::wire,
};
use anyhow::{Context, Result, anyhow, ensure};
use std::path::Path;
use vodozemac::olm::Account;
use zeroize::Zeroizing;

impl OlmStore {
    /// Open a snapshot FILE, scoped to an unlocked AUTH identity and gateway.
    /// Existing corrupt/inaccessible files are errors, never new accounts.
    pub fn open(path: impl AsRef<Path>, identity: &Identity, scope: &str) -> Result<Self> {
        Self::open_disk(Disk::open(path.as_ref(), identity, scope)?, identity)
    }

    pub(in crate::crypto::store) fn open_disk(disk: Disk, identity: &Identity) -> Result<Self> {
        Self::open_clock(disk, identity, Clock::new())
    }

    pub(in crate::crypto::store) fn open_clock(
        disk: Disk,
        identity: &Identity,
        clock: Clock,
    ) -> Result<Self> {
        let (wall, tick) = clock.sample()?;
        let state = if let Some(bytes) = disk.read()? {
            serde_json::from_slice::<Snapshot>(&bytes).context("decode Olm snapshot")?
        } else {
            let state = Snapshot {
                version: 1,
                device_id: identity.pubkey_hex.clone(),
                account_id: None,
                account: Account::new().pickle(),
                next_prekey: 1,
                peers: Vec::new(),
                sends: Vec::new(),
                claims: Vec::new(),
                deliveries: Vec::new(),
                history: Vec::new(),
                retry_high_water: wall,
            };
            disk.persist(&Zeroizing::new(serde_json::to_vec(&state)?))?;
            state
        };
        ensure!(
            state.version == 1 && state.device_id == identity.pubkey_hex,
            "Olm store version/identity mismatch"
        );
        ensure!(
            state.peers.len() <= MAX_PEERS
                && state
                    .peers
                    .iter()
                    .all(|peer| peer.sessions.len() <= MAX_SESSIONS),
            "invalid Olm session bounds"
        );
        let account = Account::from_pickle(copy(&state.account)?);
        let bundle = wire::DeviceBundle {
            identity_ed25519: account.ed25519_key().as_bytes().to_vec(),
            identity_curve25519: account.curve25519_key().as_bytes().to_vec(),
        };
        // Old v1 snapshots have no clock checkpoint. At minimum, never accept a
        // wall clock earlier than any request creation time already on disk.
        let floor = state
            .sends
            .iter()
            .map(|s| s.created_at)
            .chain(state.claims.iter().map(|c| c.created_at))
            .fold(state.retry_high_water, i64::max);
        ensure!(
            wall >= floor,
            "retry clock rolled back; correct clock before reopening"
        );
        clock.high_water.set(wall);
        clock.durable_high_water.set(state.retry_high_water);
        clock.last_wall.set(wall);
        clock.last_tick.set(tick);
        let store = Self {
            disk,
            state,
            bundle,
            clock,
        };
        store.checkpoint_time(wall)?;
        Ok(store)
    }

    /// Fatal persistence or observed clock-rollback state; drop/reopen required.
    /// Malformed peer/ciphertext/capacity errors alone do not poison the handle.
    pub fn is_poisoned(&self) -> bool {
        self.disk.poisoned.get()
    }

    pub(in crate::crypto::store) fn ready(&self) -> Result<()> {
        ensure!(
            !self.is_poisoned(),
            "Olm store is poisoned; reopen required"
        );
        Ok(())
    }

    pub(in crate::crypto::store) fn bound(&self) -> Result<&str> {
        self.ready()?;
        self.state
            .account_id
            .as_deref()
            .ok_or_else(|| anyhow!("Olm store must be bound to registered account"))
    }

    pub(in crate::crypto::store) fn candidate(&self) -> Result<Snapshot> {
        self.ready()?;
        let mut candidate: Snapshot = copy(&self.state)?;
        candidate.retry_high_water = self.clock.high_water.get();
        Ok(candidate)
    }

    pub(in crate::crypto::store) fn commit(&mut self, mut candidate: Snapshot) -> Result<()> {
        candidate.retry_high_water = candidate.retry_high_water.max(self.clock.high_water.get());
        let bytes = Zeroizing::new(serde_json::to_vec(&candidate)?);
        self.disk.persist(&bytes)?;
        self.clock
            .durable_high_water
            .set(candidate.retry_high_water);
        self.state = candidate;
        Ok(())
    }
}
