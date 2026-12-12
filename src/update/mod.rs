//! Versioning and the signed self-updater.
//!
//! The version has one source, `CARGO_PKG_VERSION` ([`CLIENT_VERSION`]); the wire protocol
//! version is [`LNEX_PROTOCOL`].
//!
//! Update flow (each step is separate, see [`install::manager::UpdateManager`]):
//!
//! 1. **check** reads the latest GitHub release of `loki5512344ss/VNOX-Client`, downloads the
//!    `manifest.json` and `manifest.json.sig` assets and verifies the Ed25519 signature over the
//!    exact manifest bytes before parsing them;
//! 2. **download** fetches the archive for this platform with a hard size bound, verifies size
//!    and SHA-256 and stores it together with the signed manifest;
//! 3. **install** re-verifies everything from disk, extracts only the expected binary and
//!    activates it atomically, keeping the previous release for rollback. It is deferred while a
//!    voice session is active.
//!
//! Release feed format produced by CI (assets of the latest, non-prerelease GitHub release):
//!
//! * `manifest.json`: `{"version","channel","min_version","published_at","artifacts":[{"os","arch","url","sha256","size"}]}`
//!   where `os`/`arch` are Rust `std::env::consts` values (`linux`/`x86_64`), `url` is an HTTPS
//!   URL on `github.com`, `sha256` is lower case hex of the archive and `size` its byte length;
//! * `manifest.json.sig`: detached Ed25519 signature over the exact bytes of `manifest.json`,
//!   as 64 raw bytes or 128 hex characters;
//! * the artifact: a `.tar.gz` holding exactly one regular file, `vnox-client`
//!   (`vnox-client.exe` on Windows), at its top level.
//!
//! `min_version` is the oldest installed version allowed to update in place; older clients are
//! told to reinstall by hand.

pub mod download;
pub mod feed;
pub mod install;

#[cfg(test)]
#[path = "../../tests/unit/update/test_support.rs"]
pub(crate) mod test_support;

#[cfg(all(test, unix))]
#[path = "../../tests/unit/update/manager_tests/mod.rs"]
mod manager_tests;

/// Version of this client, from `Cargo.toml`.
pub const CLIENT_VERSION: &str = env!("CARGO_PKG_VERSION");

/// LNEx protocol version this client speaks.
pub const LNEX_PROTOCOL: &str = crate::proto::payloads::LNEX_VERSION;

/// GitHub API host that serves release metadata.
pub const RELEASE_API_HOST: &str = "api.github.com";

/// Hosts release metadata and artifacts may be fetched from.
pub const RELEASE_HOSTS: [&str; 3] = [
    "api.github.com",
    "github.com",
    "objects.githubusercontent.com",
];

/// GitHub repository that publishes client releases.
pub const RELEASE_REPO: &str = "loki5512344ss/VNOX-Client";

/// Release channel this build follows.
pub const CHANNEL: &str = "stable";

/// Why an update step failed.
#[derive(Debug, Clone)]
pub enum UpdateError {
    /// The embedded release key is the unconfigured placeholder, so updates are disabled.
    NoReleaseKey,
    BadSignature,
    Manifest(String),
    /// The release is older than the installed version.
    Downgrade {
        installed: String,
        offered: String,
    },
    ChannelMismatch(String),
    NoArtifact,
    UrlRejected(String),
    Network(String),
    Http(u16),
    TooLarge,
    SizeMismatch,
    HashMismatch,
    UnsafeArchive(String),
    Io(String),
    AlreadyInstalled,
    NoPreviousRelease,
    NothingDownloaded,
    NoLayout,
}

impl UpdateError {
    pub(crate) fn io(error: std::io::Error) -> Self {
        UpdateError::Io(error.to_string())
    }
}

impl std::fmt::Display for UpdateError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            UpdateError::NoReleaseKey => write!(f, "no release signing key is configured"),
            UpdateError::BadSignature => write!(f, "release signature is invalid"),
            UpdateError::Manifest(why) => write!(f, "invalid release manifest: {why}"),
            UpdateError::Downgrade { installed, offered } => {
                write!(f, "refusing to downgrade from {installed} to {offered}")
            }
            UpdateError::ChannelMismatch(channel) => {
                write!(f, "release is on channel `{channel}`")
            }
            UpdateError::NoArtifact => write!(f, "release has no build for this platform"),
            UpdateError::UrlRejected(url) => write!(f, "URL not allowed: {url}"),
            UpdateError::Network(why) => write!(f, "network error: {why}"),
            UpdateError::Http(status) => write!(f, "server answered HTTP {status}"),
            UpdateError::TooLarge => write!(f, "download exceeds the allowed size"),
            UpdateError::SizeMismatch => write!(f, "download size does not match the manifest"),
            UpdateError::HashMismatch => write!(f, "download checksum does not match"),
            UpdateError::UnsafeArchive(why) => write!(f, "unsafe archive: {why}"),
            UpdateError::Io(why) => write!(f, "disk error: {why}"),
            UpdateError::AlreadyInstalled => write!(f, "this release is already installed"),
            UpdateError::NoPreviousRelease => write!(f, "there is no previous release"),
            UpdateError::NothingDownloaded => write!(f, "no verified update is downloaded"),
            UpdateError::NoLayout => write!(f, "install location is unknown"),
        }
    }
}

impl std::error::Error for UpdateError {}
