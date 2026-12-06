//! Platform paths and locale discovery, with pure environment projections.

use std::collections::BTreeMap;
use std::ffi::OsString;

pub mod locale;
pub mod paths;

/// An owned environment snapshot that preserves non-Unicode keys and values.
pub type Environment = BTreeMap<OsString, OsString>;

/// The platform whose environment conventions a pure helper should apply.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Platform {
    /// Linux home and XDG directory conventions.
    Linux,
    /// Windows profile and application-data environment conventions.
    Windows,
    /// macOS home and application-support directory conventions.
    MacOs,
}
