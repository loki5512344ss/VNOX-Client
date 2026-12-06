//! Encrypted, bounded snapshots with a lifetime advisory writer lock.

use std::{cell::Cell, fs::File, path::PathBuf};
use zeroize::Zeroizing;

mod io;
mod platform;

const MAGIC: &[u8] = b"VNOX-OLM-SNAPSHOT-v1\0";
pub(super) const MAX_SNAPSHOT: usize = 32 * 1024 * 1024;

pub(super) struct Disk {
    path: PathBuf,
    key: Zeroizing<[u8; 32]>,
    _lock: File,
    pub poisoned: Cell<bool>,
    #[cfg(test)]
    pub fault: std::cell::Cell<Option<SyncPoint>>,
}

#[cfg(test)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum SyncPoint {
    AfterRename,
    RecoveryFile,
    RecoveryDirectory,
}

#[cfg(not(any(unix, windows)))]
compile_error!("Olm snapshot durability is implemented only for Unix and Windows");
