//! Real Central browser sign-in and identity-bound account admission.
//!
//! Device/refresh secrets never enter browser URLs or logs. The identity private key
//! stays on this device; account proofs contain only the matching public key.
use crate::crypto::identity::Identity;
use crate::util::{encoding::hex, platform::paths};
use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    path::PathBuf,
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use tokio::sync::{mpsc, watch};

pub const CENTRAL_ORIGIN: &str = "https://central.loki-code.dev";
const MAX_RESPONSE: usize = 32 * 1024;

/// Enrollment is missing or revoked: another browser approval is required.
#[derive(Debug)]
pub struct SignInRequired;
impl std::fmt::Display for SignInRequired {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("Central sign-in expired or was revoked; sign in again")
    }
}
impl std::error::Error for SignInRequired {}

/// Public account details safe to show in desktop UI.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct AccountSummary {
    pub user_id: String,
    pub handle: String,
    pub display_name: String,
    pub avatar_url: Option<String>,
    #[serde(default)]
    pub profile_complete: bool,
}

/// Non-secret, identity-scoped profile notification; credentials never enter UI events.
#[derive(Clone)]
pub struct ProfileUpdate {
    pub proof: Option<Vec<u8>>,
    pub epoch: u64,
    pub public_key: String,
    pub user: AccountSummary,
}
static ENROLLMENT_EPOCH: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
pub fn enrollment_epoch() -> u64 {
    ENROLLMENT_EPOCH.load(std::sync::atomic::Ordering::SeqCst)
}
fn enrollment_changed() {
    ENROLLMENT_EPOCH.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
}
static PROFILE_UPDATES: std::sync::LazyLock<watch::Sender<Option<ProfileUpdate>>> =
    std::sync::LazyLock::new(|| watch::channel(None).0);
static PROFILE_REQUESTS: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
static STORE_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
pub fn subscribe_profiles() -> watch::Receiver<Option<ProfileUpdate>> {
    PROFILE_UPDATES.subscribe()
}
pub fn latest_profile() -> Option<ProfileUpdate> {
    PROFILE_UPDATES.borrow().clone()
}

/// A pending login contains a bearer secret. Intentionally does not implement Debug.
pub struct PendingLogin {
    pub verification_uri: String,
    pub public_key: String,
    pub expires_at: i64,
    device_secret: String,
}

/// Sign-in progress, containing no device or refresh secret.
#[derive(Debug, Clone)]
pub enum LoginEvent {
    ApprovalRequired {
        verification_uri: String,
        public_key: String,
        expires_at: i64,
    },
}

mod login;
mod profile;
mod storage;

pub use login::{begin, cancel, poll, sign_in};
pub(crate) use profile::validate_proof;
pub use profile::{admission_proof, refresh_profile, set_avatar, set_display_name};
pub use storage::{current, retry_revocations, sign_out};

fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64
}
fn client() -> Result<reqwest::Client> {
    // reqwest uses `rustls-no-provider`: a process-wide ring provider must exist first.
    #[allow(
        deprecated,
        reason = "preserve existing ring backend; review provider migration separately"
    )]
    let _ = rustls::crypto::ring::default_provider().install_default();
    Ok(reqwest::Client::builder()
        .https_only(true)
        .redirect(reqwest::redirect::Policy::none())
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(10))
        .user_agent("VNOX-Desktop/0.1")
        .build()?)
}
async fn response_json(response: reqwest::Response) -> Result<Value> {
    ensure!(
        response.content_length().unwrap_or(0) <= MAX_RESPONSE as u64,
        "Central response exceeds size limit"
    );
    let mut response = response;
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await? {
        ensure!(
            bytes.len() + chunk.len() <= MAX_RESPONSE,
            "Central response exceeds size limit"
        );
        bytes.extend_from_slice(&chunk);
    }
    serde_json::from_slice(&bytes).context("Invalid response from Central")
}
async fn post(path: &str, body: &Value) -> Result<reqwest::Response> {
    client()?
        .post(format!("{CENTRAL_ORIGIN}{path}"))
        .json(body)
        .send()
        .await
        .context("Cannot reach Central; check your connection and retry")
}
fn field<'a>(value: &'a Value, key: &str) -> Result<&'a str> {
    value
        .get(key)
        .and_then(Value::as_str)
        .with_context(|| format!("Central response is missing {key}"))
}
fn validate_key(identity: &Identity) -> Result<()> {
    let key = identity
        .signing_key()
        .context("Unlock your local identity before signing in")?;
    ensure!(
        hex::encode(&key.verifying_key().to_bytes()) == identity.pubkey_hex,
        "Local identity key mismatch"
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    include!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/unit/net__account__tests.rs"
    ));
}
