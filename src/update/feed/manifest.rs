//! Release manifest: the signed description of one release.

use semver::Version;
use serde::{Deserialize, Serialize};

use super::super::UpdateError;
use super::keys;

/// Manifest format version understood by this client.
pub const SCHEMA: u32 = 1;

/// Product name expected in the manifest.
pub const PRODUCT: &str = "vnox-client";

/// Largest manifest accepted, in bytes.
pub const MAX_MANIFEST_BYTES: usize = 64 * 1024;

/// One downloadable build of the client.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Artifact {
    /// File name of the release asset.
    #[serde(default)]
    pub name: String,
    /// `<os>-<arch>` using `std::env::consts` values, for example `linux-x86_64`.
    pub platform: String,
    pub url: String,
    /// Lower case hex SHA-256 of the downloaded archive.
    pub sha256: String,
    pub size: u64,
}

/// The release manifest published as the `manifest.json` release asset.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Manifest {
    /// Manifest format version, currently 1.
    pub schema: u32,
    /// Always `vnox-client`.
    pub product: String,
    pub version: String,
    pub channel: String,
    /// Oldest installed version that may update in place. Older clients must reinstall.
    pub min_version: String,
    /// RFC 3339 publication time, informational.
    pub published_at: String,
    pub artifacts: Vec<Artifact>,
}

impl Manifest {
    /// Verifies the detached signature over the exact `bytes`, then parses them.
    pub fn verify_and_parse(
        public_keys: &[[u8; 32]],
        bytes: &[u8],
        signature: &[u8],
    ) -> Result<Manifest, UpdateError> {
        keys::verify_any(public_keys, bytes, signature)?;
        if bytes.len() > MAX_MANIFEST_BYTES {
            return Err(UpdateError::Manifest("manifest too large".into()));
        }
        let manifest: Manifest = serde_json::from_slice(bytes)
            .map_err(|error| UpdateError::Manifest(error.to_string()))?;
        if manifest.schema != SCHEMA || manifest.product != PRODUCT {
            return Err(UpdateError::Manifest(
                "unsupported schema or product".into(),
            ));
        }
        manifest.version()?;
        manifest.min_version()?;
        Ok(manifest)
    }

    pub fn version(&self) -> Result<Version, UpdateError> {
        parse_version(&self.version)
    }

    pub fn min_version(&self) -> Result<Version, UpdateError> {
        parse_version(&self.min_version)
    }

    /// The artifact built for this platform, if the release has one.
    pub fn artifact_for(&self, platform: &str) -> Option<&Artifact> {
        self.artifacts
            .iter()
            .find(|artifact| artifact.platform == platform)
    }
}

/// Parses a version, tolerating a leading `v`.
pub fn parse_version(text: &str) -> Result<Version, UpdateError> {
    Version::parse(text.trim().trim_start_matches('v'))
        .map_err(|_| UpdateError::Manifest(format!("invalid version `{text}`")))
}

#[cfg(test)]
pub(crate) mod test_support {
    include!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/unit/update__manifest__test_support.rs"
    ));
}

#[cfg(test)]
mod tests {
    include!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/unit/update__manifest__tests.rs"
    ));
}
