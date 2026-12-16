//! Transactional Olm state and authenticated application messages.
//!
//! Directory key pinning is TOFU within this store, not SAS or cross-signing.

use super::disk::Disk;
use state::{clock::Clock, records::Snapshot};

mod inbound;
mod outbound;
mod sessions;
mod state;
mod verification;

pub use state::records::OlmMessage;

const ALGORITHM: &str = "ln.encryption.olm.v1";

const MAX_PEERS: usize = 1024;
const MAX_SESSIONS: usize = 16;
const MAX_PRIVATE_PREKEYS: usize = 1000; // Below vodozemac 0.12's 5,000-key eviction threshold.
const MAX_RECORDS: usize = 50_000;

/// A single-writer, encrypted Olm store. Every mutation commits before returning.
///
/// A persistence error poisons this instance. Drop/reopen it before further crypto
/// operations: a rename may have succeeded even when directory fsync failed.
pub struct OlmStore {
    disk: Disk,
    state: Snapshot,
    bundle: crate::proto::devices::DeviceBundle,
    clock: Clock,
}

impl OlmStore {
    /// The immutable public Olm identity bundle (not AUTH keys/private pickles).
    pub fn bundle(&self) -> crate::proto::devices::DeviceBundle {
        self.bundle.clone()
    }

    /// Durable sent/received history, one record per logical message.
    pub fn history(&self) -> Vec<OlmMessage> {
        self.state.history.clone()
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/e2ee/review/tests.rs"]
mod review_tests;
