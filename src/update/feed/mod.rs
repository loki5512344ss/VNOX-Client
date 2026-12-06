//! Where release metadata comes from.

use std::future::Future;
use std::pin::Pin;

use serde::Deserialize;

use self::manifest::MAX_MANIFEST_BYTES;
use super::UpdateError;
use super::download::http;
use super::download::http::url::HttpPolicy;

pub mod keys;
pub mod manifest;

const MAX_RELEASE_JSON_BYTES: u64 = 512 * 1024;
const MAX_SIGNATURE_BYTES: u64 = 4096;

/// Optional hook for asking the Central server which client version is latest.
///
/// No Central endpoint for this is documented yet, so the client ships without an implementation.
/// A source is advisory only: its answer is shown to the person but never causes anything to be
/// downloaded or installed; only the signed Gitea manifest does.
pub trait CentralVersionSource: Send + Sync {
    fn latest_version(
        &self,
    ) -> Pin<Box<dyn Future<Output = Result<Option<String>, UpdateError>> + Send + '_>>;
}

#[derive(Deserialize)]
struct Release {
    #[serde(default)]
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
    browser_download_url: String,
}

/// Downloads `manifest.json` and `manifest.json.sig` of the latest Gitea release.
/// Returns `(manifest_bytes, signature_bytes)`, both still unverified.
pub async fn fetch_latest_manifest(
    policy: &HttpPolicy,
    api_base: &str,
    repo: &str,
) -> Result<(Vec<u8>, Vec<u8>), UpdateError> {
    let api = format!("{api_base}/api/v1/repos/{repo}/releases/latest");
    let json = http::fetch_bytes(policy, &api, MAX_RELEASE_JSON_BYTES).await?;
    let release: Release =
        serde_json::from_slice(&json).map_err(|e| UpdateError::Manifest(e.to_string()))?;
    let find = |name: &str| {
        release
            .assets
            .iter()
            .find(|asset| asset.name == name)
            .map(|asset| asset.browser_download_url.clone())
            .ok_or_else(|| UpdateError::Manifest(format!("release has no `{name}` asset")))
    };
    let manifest_url = find("manifest.json")?;
    let signature_url = find("manifest.json.sig")?;
    let manifest = http::fetch_bytes(policy, &manifest_url, MAX_MANIFEST_BYTES as u64).await?;
    let signature = http::fetch_bytes(policy, &signature_url, MAX_SIGNATURE_BYTES).await?;
    Ok((manifest, signature))
}
