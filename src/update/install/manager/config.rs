//! Environment configuration and verification of signed releases on disk.

use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

use crate::update::download::http::url::{HttpPolicy, Url};
use crate::update::feed::keys;
use crate::update::feed::manifest::{Artifact, Manifest, parse_version};
use crate::update::install::layout::Layout;
use crate::update::{CHANNEL, CLIENT_VERSION, RELEASE_API_HOST, RELEASE_REPO, UpdateError};
use crate::util::encoding::hex;

pub(super) const MANIFEST_FILE: &str = "manifest.json";
pub(super) const SIGNATURE_FILE: &str = "manifest.json.sig";
pub(super) const ARCHIVE_FILE: &str = "artifact.tar.gz";

/// Everything the updater needs to know about its environment.
#[derive(Clone, Debug)]
pub struct UpdateConfig {
    /// GitHub API base URL, without a trailing slash.
    pub api_base: String,
    pub repo: String,
    pub channel: String,
    /// Accepted release keys; more than one only while a key is being rotated.
    pub public_keys: Vec<[u8; 32]>,
    pub http: HttpPolicy,
    pub layout: Layout,
    /// Version of the running client.
    pub installed_version: String,
    pub os: String,
    pub arch: String,
    /// Largest archive accepted.
    pub max_artifact_bytes: u64,
    /// Largest binary extracted from an archive.
    pub max_binary_bytes: u64,
}

impl UpdateConfig {
    /// Production configuration: the embedded key, the release host only, this build's version.
    pub fn production(layout: Layout) -> Self {
        Self {
            api_base: format!("https://{RELEASE_API_HOST}"),
            repo: RELEASE_REPO.to_string(),
            channel: CHANNEL.to_string(),
            public_keys: keys::production_keys(),
            http: HttpPolicy::production(),
            layout,
            installed_version: CLIENT_VERSION.to_string(),
            os: std::env::consts::OS.to_string(),
            arch: std::env::consts::ARCH.to_string(),
            max_artifact_bytes: 256 * 1024 * 1024,
            max_binary_bytes: 512 * 1024 * 1024,
        }
    }
}

impl UpdateConfig {
    /// Applies the version, channel and artifact rules to a verified manifest. Returns the
    /// artifact to download, or `None` when the installed version is already current.
    pub(crate) fn evaluate(&self, manifest: &Manifest) -> Result<Option<Artifact>, UpdateError> {
        if manifest.channel != self.channel {
            return Err(UpdateError::ChannelMismatch(manifest.channel.clone()));
        }
        let offered = manifest.version()?;
        let installed = parse_version(&self.installed_version)?;
        if offered == installed {
            return Ok(None);
        }
        if offered < installed {
            return Err(UpdateError::Downgrade {
                installed: installed.to_string(),
                offered: offered.to_string(),
            });
        }
        let artifact = manifest
            .artifact_for(&format!("{}-{}", self.os, self.arch))
            .ok_or(UpdateError::NoArtifact)?
            .clone();
        let digest_ok = artifact.sha256.len() == 64
            && artifact
                .sha256
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
        if !digest_ok || artifact.size == 0 || artifact.size > self.max_artifact_bytes {
            return Err(UpdateError::Manifest("bad artifact entry".into()));
        }
        Url::parse(&artifact.url, &self.http)?;
        Ok(Some(artifact))
    }

    /// Re-verifies a staged download from disk: signature, version, size and checksum.
    /// Nothing from `dir` is trusted until this succeeds.
    pub(crate) fn verify_staged(&self, dir: &Path) -> Result<(String, PathBuf), UpdateError> {
        let read = |name: &str| std::fs::read(dir.join(name)).map_err(UpdateError::io);
        let bytes = read(MANIFEST_FILE)?;
        let signature = read(SIGNATURE_FILE)?;
        let manifest = Manifest::verify_and_parse(&self.public_keys, &bytes, &signature)?;
        let artifact = self
            .evaluate(&manifest)?
            .ok_or(UpdateError::AlreadyInstalled)?;
        let archive = dir.join(ARCHIVE_FILE);
        let meta = std::fs::metadata(&archive).map_err(UpdateError::io)?;
        if meta.len() != artifact.size {
            return Err(UpdateError::SizeMismatch);
        }
        let mut hasher = Sha256::new();
        let mut file = std::fs::File::open(&archive).map_err(UpdateError::io)?;
        let mut buffer = [0u8; 64 * 1024];
        loop {
            let read = std::io::Read::read(&mut file, &mut buffer).map_err(UpdateError::io)?;
            if read == 0 {
                break;
            }
            hasher.update(&buffer[..read]);
        }
        if hex::encode(&hasher.finalize()) != artifact.sha256 {
            return Err(UpdateError::HashMismatch);
        }
        Ok((
            manifest.version.trim_start_matches('v').to_string(),
            archive,
        ))
    }
}
