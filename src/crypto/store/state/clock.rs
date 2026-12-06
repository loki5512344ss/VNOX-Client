//! Monotonic retry eligibility and durable wall-clock checkpoints.

use super::super::OlmStore;
use super::records::uuid;
use anyhow::{Result, anyhow, bail, ensure};
use std::{
    cell::Cell,
    time::{Instant, SystemTime, UNIX_EPOCH},
};
use zeroize::Zeroizing;

const RETRY_MS: i64 = 604_800_000;
pub(in crate::crypto::store) struct Clock {
    pub(in crate::crypto::store) started: Instant,
    pub(in crate::crypto::store) high_water: Cell<i64>,
    pub(in crate::crypto::store) durable_high_water: Cell<i64>,
    pub(in crate::crypto::store) last_wall: Cell<i64>,
    pub(in crate::crypto::store) last_tick: Cell<u64>,
    #[cfg(any(debug_assertions, test))]
    pub(in crate::crypto::store) wall_override: Cell<Option<i64>>,
    #[cfg(test)]
    pub(in crate::crypto::store) elapsed_override: Cell<Option<u64>>,
}

impl Clock {
    pub(in crate::crypto::store) fn new() -> Self {
        Self {
            started: Instant::now(),
            high_water: Cell::new(0),
            durable_high_water: Cell::new(0),
            last_wall: Cell::new(0),
            last_tick: Cell::new(0),
            #[cfg(any(debug_assertions, test))]
            wall_override: Cell::new(None),
            #[cfg(test)]
            elapsed_override: Cell::new(None),
        }
    }

    pub(in crate::crypto::store) fn sample(&self) -> Result<(i64, u64)> {
        let wall = now()?;
        #[cfg(any(debug_assertions, test))]
        let wall = self.wall_override.get().unwrap_or(wall);
        let elapsed = u64::try_from(self.started.elapsed().as_millis())?;
        #[cfg(test)]
        let elapsed = self.elapsed_override.get().unwrap_or(elapsed);
        Ok((wall, elapsed))
    }
}

impl OlmStore {
    /// Per-instance wall-clock override for debug integration tests only. This
    /// changes neither persisted request ages nor the retry guard's clock memory.
    #[cfg(any(debug_assertions, test))]
    pub fn set_test_time(&mut self, millis: Option<i64>) {
        self.clock.wall_override.set(millis);
    }

    /// Check a durably recorded original SEND/CLAIM immediately before each wire
    /// transmission, including previously queued/cached work. Never refresh its
    /// UUID, body or creation time. Expiry/high-water observations commit first.
    pub fn check_retry(&mut self, request_id: &str) -> Result<()> {
        self.bound()?;
        uuid(request_id)?;
        let created = if let Some(send) = self
            .state
            .sends
            .iter()
            .find(|s| s.request.request_id == request_id)
        {
            ensure!(!send.confirmed, "send is already confirmed");
            send.created_at
        } else {
            self.state
                .claims
                .iter()
                .find(|c| c.request.request_id == request_id)
                .ok_or_else(|| anyhow!("unknown send/claim request"))?
                .created_at
        };
        let current = self.observe_time()?;
        self.checkpoint_time(current)?;
        ensure!(
            eligible(created, current),
            "uncertain request expired; automatic retry forbidden"
        );
        Ok(())
    }

    // Cell is deliberately limited to clock metadata and disk poison. The store
    // remains Send (not Sync); shared-read retry accessors can checkpoint time
    // without changing public signatures or exposing uncommitted crypto state.
    pub(in crate::crypto::store) fn observe_time(&self) -> Result<i64> {
        self.ready()?;
        let (wall, tick) = match self.clock.sample() {
            Ok(sample) => sample,
            Err(error) => {
                self.disk.poisoned.set(true);
                return Err(error);
            }
        };
        if wall < self.clock.last_wall.get() || tick < self.clock.last_tick.get() {
            self.disk.poisoned.set(true);
            bail!("retry clock rolled back; correct clock and reopen required");
        }
        let delta = i64::try_from(tick - self.clock.last_tick.get())?;
        let current = wall.max(
            self.clock
                .high_water
                .get()
                .checked_add(delta)
                .ok_or_else(|| anyhow!("retry clock overflow"))?,
        );
        self.clock.high_water.set(current);
        self.clock.last_wall.set(wall);
        self.clock.last_tick.set(tick);
        Ok(current)
    }

    pub(in crate::crypto::store) fn checkpoint_time(&self, current: i64) -> Result<()> {
        self.ready()?;
        if current > self.clock.durable_high_water.get() {
            let mut candidate = self.candidate()?;
            candidate.retry_high_water = current;
            self.disk
                .persist(&Zeroizing::new(serde_json::to_vec(&candidate)?))?;
            self.clock.durable_high_water.set(current);
        }
        Ok(())
    }

    pub(in crate::crypto::store) fn retry_checkpoint(&self) -> Result<i64> {
        let current = self.observe_time()?;
        self.checkpoint_time(current)?;
        Ok(current)
    }
}

pub(in crate::crypto::store) fn now() -> Result<i64> {
    Ok(i64::try_from(
        SystemTime::now().duration_since(UNIX_EPOCH)?.as_millis(),
    )?)
}

pub(in crate::crypto::store) fn eligible(created_at: i64, now: i64) -> bool {
    now >= created_at && now - created_at <= RETRY_MS
}
