//! Release manifest: the signed description of one release.

use semver::Version;
use serde::{Deserialize, Serialize};

use super::{UpdateError, keys};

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
pub(crate) fn sample(version: &str, url: &str, sha256: &str, size: u64) -> Manifest {
    Manifest {
        schema: SCHEMA,
        product: PRODUCT.into(),
        version: version.into(),
        channel: "stable".into(),
        min_version: "0.1.0".into(),
        published_at: "2026-11-01T00:00:00Z".into(),
        artifacts: vec![Artifact {
            name: "artifact".into(),
            platform: format!("{}-{}", std::env::consts::OS, std::env::consts::ARCH),
            url: url.into(),
            sha256: sha256.into(),
            size,
        }],
    }
}

#[cfg(test)]
mod tests {
    use super::super::keys::test_keys::{public, sign};
    use super::*;

    #[test]
    fn signed_manifest_parses() {
        let bytes =
            serde_json::to_vec(&sample("0.2.0", "https://git.wihuk.pro/x", "ab", 1)).unwrap();
        let manifest = Manifest::verify_and_parse(&[public()], &bytes, &sign(&bytes)).unwrap();
        assert_eq!(manifest.version().unwrap(), Version::new(0, 2, 0));
    }

    #[test]
    fn tampered_manifest_is_rejected_before_parsing() {
        let mut bytes =
            serde_json::to_vec(&sample("0.2.0", "https://git.wihuk.pro/x", "ab", 1)).unwrap();
        let sig = sign(&bytes);
        bytes[2] ^= 0x20;
        assert!(matches!(
            Manifest::verify_and_parse(&[public()], &bytes, &sig),
            Err(UpdateError::BadSignature)
        ));
    }

    #[test]
    fn signed_garbage_is_a_manifest_error() {
        let bytes = b"not json";
        assert!(matches!(
            Manifest::verify_and_parse(&[public()], bytes, &sign(bytes)),
            Err(UpdateError::Manifest(_))
        ));
    }
}
