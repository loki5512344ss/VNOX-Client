//! Real Central browser sign-in and identity-bound account admission.
//!
//! Device/refresh secrets never enter browser URLs or logs. The identity private key
//! stays on this device; account proofs contain only the matching public key.
use crate::identity::Identity;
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

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct StoredAccount {
    version: u32,
    public_key: String,
    refresh_secret: String,
    user: AccountSummary,
}

fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64
}
fn client() -> Result<reqwest::Client> {
    // reqwest uses `rustls-no-provider`: a process-wide ring provider must exist first.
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
        hex::encode(key.verifying_key().to_bytes()) == identity.pubkey_hex,
        "Local identity key mismatch"
    );
    Ok(())
}

/// Start a 10-minute pairing request. Open only its verification_uri in the browser.
pub async fn begin(identity: &Identity) -> Result<PendingLogin> {
    validate_key(identity)?;
    let _ = tokio::time::timeout(Duration::from_secs(2), retry_revocations()).await;
    let response = post(
        "/v1/auth/desktop/start",
        &json!({"public_key":identity.pubkey_hex}),
    )
    .await?;
    ensure!(
        response.status().is_success(),
        "Central could not start sign-in; retry shortly"
    );
    let value = response_json(response).await?;
    let uri = field(&value, "verification_uri")?.to_owned();
    let parsed = reqwest::Url::parse(&uri)?;
    ensure!(
        parsed.origin().ascii_serialization() == CENTRAL_ORIGIN
            && parsed.path() == "/desktop"
            && parsed.username().is_empty()
            && parsed.password().is_none(),
        "Central returned an invalid approval URL"
    );
    let expires_at = value
        .get("expires_at")
        .and_then(Value::as_i64)
        .context("Missing sign-in expiry")?;
    ensure!(
        expires_at > now() && expires_at <= now() + 610,
        "Invalid sign-in expiry"
    );
    let device_secret = field(&value, "device_secret")?.to_owned();
    ensure!(
        device_secret.len() == 64 && hex::decode(&device_secret).is_ok(),
        "Invalid device request"
    );
    Ok(PendingLogin {
        verification_uri: uri,
        public_key: identity.pubkey_hex.clone(),
        expires_at,
        device_secret,
    })
}

/// Poll once. Call at most once per five seconds. Approved requests are single-use.
pub async fn poll(pending: &PendingLogin, identity: &Identity) -> Result<Option<AccountSummary>> {
    ensure!(
        pending.public_key == identity.pubkey_hex,
        "Identity changed during sign-in"
    );
    ensure!(pending.expires_at > now(), "Sign-in expired; start again");
    let response = post(
        "/v1/auth/desktop/poll",
        &json!({"device_secret":pending.device_secret}),
    )
    .await?;
    if response.status() == reqwest::StatusCode::ACCEPTED {
        return Ok(None);
    }
    ensure!(
        response.status().is_success(),
        "Sign-in expired or was canceled; start again"
    );
    let value = response_json(response).await?;
    validate_proof(&value, identity)?;
    let user: AccountSummary = serde_json::from_value(
        value
            .get("user")
            .cloned()
            .context("Missing Central account")?,
    )?;
    let refresh_secret = field(&value, "refresh_secret")?.to_owned();
    ensure!(
        refresh_secret.len() == 64 && hex::decode(&refresh_secret).is_ok(),
        "Invalid Central enrollment"
    );
    save(&StoredAccount {
        version: 1,
        public_key: identity.pubkey_hex.clone(),
        refresh_secret,
        user: user.clone(),
    })?;
    Ok(Some(user))
}

/// Cancel a pending pairing. Expiry remains enforced if Central is unreachable.
pub async fn cancel(pending: &PendingLogin) -> Result<()> {
    let response = post(
        "/v1/auth/desktop/cancel",
        &json!({"device_secret":pending.device_secret}),
    )
    .await?;
    ensure!(
        response.status().is_success(),
        "Could not cancel sign-in at Central"
    );
    Ok(())
}

/// Run the complete cancellable device flow. The UI opens the URL from LoginEvent.
/// Sending true on cancel stops polling and attempts server-side cancellation.
pub async fn sign_in(
    identity: &Identity,
    updates: mpsc::UnboundedSender<LoginEvent>,
    mut cancellation: watch::Receiver<bool>,
) -> Result<AccountSummary> {
    ensure!(!*cancellation.borrow(), "Sign-in canceled");
    let pending = begin(identity).await?;
    if updates
        .send(LoginEvent::ApprovalRequired {
            verification_uri: pending.verification_uri.clone(),
            public_key: pending.public_key.clone(),
            expires_at: pending.expires_at,
        })
        .is_err()
    {
        let _ = cancel(&pending).await;
        bail!("Sign-in window closed");
    }
    loop {
        tokio::select! {
            _=tokio::time::sleep(Duration::from_secs(5))=>{},
            _=cancellation.changed()=>{
                let _=cancel(&pending).await;
                bail!("Sign-in canceled");
            }
        }
        if *cancellation.borrow() {
            let _ = cancel(&pending).await;
            bail!("Sign-in canceled");
        }
        // Cancel in-flight polls too. Hub cancellation also revokes a consumed
        // enrollment if the approved HTTP reply was lost.
        let approved = tokio::select! {
            result=poll(&pending,identity)=>match result {
                Ok(approved)=>approved,
                Err(error)=>{let _=cancel(&pending).await;return Err(error)}
            },
            _=cancellation.changed()=>{
                let _=cancel(&pending).await;
                bail!("Sign-in canceled");
            }
        };
        if let Some(user) = approved {
            if *cancellation.borrow() {
                let cleared = clear();
                let _ = cancel(&pending).await;
                cleared?;
                bail!("Sign-in canceled");
            }
            return Ok(user);
        }
    }
}

/// Locally enrolled account for UI startup. Admission always refreshes online.
pub fn current(identity: &Identity) -> Result<Option<AccountSummary>> {
    Ok(load(identity)?.map(|stored| stored.user))
}

/// Revoke enrollment and remove local credentials. Disconnect gateway sessions in UI
/// before calling this function; admission proofs expire within ten minutes.
pub async fn sign_out(identity: &Identity) -> Result<()> {
    let stored = match load(identity) {
        Ok(stored) => stored,
        Err(error) => {
            clear()?;
            return Err(error);
        }
    };
    if let Some(stored) = stored {
        // Rename atomically disables admission while preserving the secret needed to
        // retry revocation after an outage. Tombstones are never loaded for admission.
        let tombstone = {
            let _guard = STORE_LOCK
                .lock()
                .map_err(|_| anyhow::anyhow!("Account state is unavailable"))?;
            let current = load(identity)?.ok_or(SignInRequired)?;
            ensure!(
                current.refresh_secret == stored.refresh_secret,
                "Central enrollment changed during sign-out"
            );
            let tombstone = queue_revocation(&path())?;
            enrollment_changed();
            tombstone
        };
        revoke_secret(&stored.refresh_secret).await?;
        std::fs::remove_file(tombstone)?;
    } else {
        clear()?;
    }
    Ok(())
}

async fn revoke_secret(secret: &str) -> Result<()> {
    let response = post("/v1/auth/desktop/revoke", &json!({"refresh_secret":secret})).await?;
    ensure!(
        response.status().is_success(),
        "Signed out locally; Central revocation is queued for retry"
    );
    Ok(())
}
fn queue_revocation(active: &std::path::Path) -> Result<PathBuf> {
    let directory = active.parent().context("Missing account directory")?;
    let tombstone = directory.join(format!("pending-revocation-{}.json", uuid::Uuid::new_v4()));
    std::fs::rename(active, &tombstone)?;
    #[cfg(unix)]
    std::fs::File::open(directory)?.sync_all()?;
    Ok(tombstone)
}
/// Retry admission-disabled revocations left by a previous offline sign-out. Callers
/// bound the total attempt time; retries are safe because Hub revocation is idempotent.
pub async fn retry_revocations() -> Result<()> {
    let active = path();
    let Some(directory) = active.parent() else {
        return Ok(());
    };
    let entries = match std::fs::read_dir(directory) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(error.into()),
    };
    for entry in entries.take(64) {
        let entry = entry?;
        let name = entry.file_name();
        let Some(name) = name.to_str() else { continue };
        if !name.starts_with("pending-revocation-") || !name.ends_with(".json") {
            continue;
        }
        let file = std::fs::File::open(entry.path())?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            ensure!(
                file.metadata()?.permissions().mode() & 0o077 == 0,
                "Revocation credentials must remain private"
            );
        }
        ensure!(
            file.metadata()?.len() <= MAX_RESPONSE as u64,
            "Revocation credentials too large"
        );
        let stored: StoredAccount = serde_json::from_reader(file)?;
        revoke_secret(&stored.refresh_secret).await?;
        std::fs::remove_file(entry.path())?;
    }
    Ok(())
}

/// Obtain a fresh identity-bound signed proof for every gateway admission. Missing or
/// revoked enrollment and Central outage fail closed; no anonymous fallback exists.
pub async fn admission_proof(identity: &Identity) -> Result<Vec<u8>> {
    validate_key(identity)?;
    let _ = tokio::time::timeout(Duration::from_secs(2), retry_revocations()).await;
    let value = refresh(identity).await?;
    validate_proof(&value, identity)
}

/// Refresh public profile at startup/settings entry and periodically; also refresh admission.
pub async fn refresh_profile(identity: &Identity) -> Result<AccountSummary> {
    let value = refresh(identity).await?;
    summary(&value, identity, true)
}
async fn refresh(identity: &Identity) -> Result<Value> {
    let _request = PROFILE_REQUESTS.lock().await;
    validate_key(identity)?;
    let stored = load(identity)?.ok_or(SignInRequired)?;
    let response = post(
        "/v1/auth/desktop/refresh",
        &json!({"refresh_secret":stored.refresh_secret}),
    )
    .await?;
    if response.status() == reqwest::StatusCode::UNAUTHORIZED {
        return Err(SignInRequired.into());
    }
    ensure!(
        response.status().is_success(),
        "Central could not refresh your profile; retry shortly"
    );
    let value = response_json(response).await?;
    let proof = validate_proof(&value, identity)?;
    let user = summary(&value, identity, true)?;
    update_summary(identity, &stored, user, Some(proof))?;
    Ok(value)
}
fn summary(value: &Value, identity: &Identity, proof_required: bool) -> Result<AccountSummary> {
    let user: AccountSummary = serde_json::from_value(
        value
            .get("user")
            .cloned()
            .context("Missing Central account")?,
    )?;
    ensure!(
        uuid::Uuid::parse_str(&user.user_id).is_ok_and(|id| !id.is_nil()),
        "Invalid Central account"
    );
    ensure!(
        !user.display_name.trim().is_empty() && user.display_name.chars().count() <= 64,
        "Invalid Central profile name"
    );
    if proof_required {
        let claim: Value = serde_json::from_slice(&hex::decode(field(
            value
                .get("account_proof")
                .context("Missing account proof")?,
            "claims",
        )?)?)?;
        ensure!(
            field(&claim, "subject")? == user.user_id
                && field(&claim, "public_key")? == identity.pubkey_hex,
            "Central profile does not match admission proof"
        );
    }
    Ok(user)
}
fn update_summary(
    identity: &Identity,
    enrolled: &StoredAccount,
    user: AccountSummary,
    proof: Option<Vec<u8>>,
) -> Result<()> {
    let _guard = STORE_LOCK
        .lock()
        .map_err(|_| anyhow::anyhow!("Account state is unavailable"))?;
    update_summary_at(&path(), identity, enrolled, user.clone())?;
    PROFILE_UPDATES.send_replace(Some(ProfileUpdate {
        proof,
        epoch: enrollment_epoch(),
        public_key: identity.pubkey_hex.clone(),
        user,
    }));
    Ok(())
}

fn update_summary_at(
    account_path: &std::path::Path,
    identity: &Identity,
    enrolled: &StoredAccount,
    user: AccountSummary,
) -> Result<()> {
    ensure!(
        user.user_id == enrolled.user.user_id,
        "Central account changed unexpectedly"
    );
    let mut current = load_at(account_path, identity)?.ok_or(SignInRequired)?;
    ensure!(
        current.refresh_secret == enrolled.refresh_secret,
        "Central enrollment changed during request"
    );
    current.user = user;
    save_at(account_path, &current)
}

/// Save a cropped PNG to the enrolled Central account, or remove its custom photo.
pub async fn set_avatar(
    identity: &Identity,
    png: Option<Vec<u8>>,
    epoch: u64,
) -> Result<AccountSummary> {
    let method = if png.is_some() {
        reqwest::Method::POST
    } else {
        reqwest::Method::DELETE
    };
    mutation(
        identity,
        "/v1/auth/desktop/avatar",
        method,
        png.unwrap_or_default(),
        "image/png",
        epoch,
    )
    .await
}
/// Set the account's display name without changing its unique handle or device keys.
pub async fn set_display_name(
    identity: &Identity,
    name: &str,
    epoch: u64,
) -> Result<AccountSummary> {
    mutation(
        identity,
        "/v1/auth/desktop/profile",
        reqwest::Method::POST,
        serde_json::to_vec(&json!({"display_name":name}))?,
        "application/json",
        epoch,
    )
    .await
}
async fn mutation(
    identity: &Identity,
    path: &str,
    method: reqwest::Method,
    body: Vec<u8>,
    content_type: &str,
    epoch: u64,
) -> Result<AccountSummary> {
    use ed25519_dalek::Signer;
    use sha2::{Digest, Sha256};
    let _request = PROFILE_REQUESTS.lock().await;
    ensure!(
        epoch == enrollment_epoch(),
        "Account changed; choose your profile again"
    );
    validate_key(identity)?;
    let stored = load(identity)?.ok_or(SignInRequired)?;
    ensure!(
        body.len() <= 2 * 1024 * 1024,
        "Profile upload exceeds size limit"
    );
    let timestamp = now().to_string();
    let mut transcript = b"VNOX-CENTRAL-PROFILE-v1\0".to_vec();
    transcript.extend_from_slice(method.as_str().as_bytes());
    transcript.push(0);
    transcript.extend_from_slice(path.as_bytes());
    transcript.push(0);
    transcript.extend_from_slice(timestamp.as_bytes());
    transcript.push(0);
    transcript.extend_from_slice(&Sha256::digest(&body));
    let signature = identity
        .signing_key()
        .context("Unlock your identity to change your profile")?
        .sign(&transcript);
    let response = client()?
        .request(method, format!("{CENTRAL_ORIGIN}{path}"))
        .bearer_auth(&stored.refresh_secret)
        .header("x-vnox-public-key", &identity.pubkey_hex)
        .header("x-vnox-timestamp", timestamp)
        .header("x-vnox-signature", hex::encode(signature.to_bytes()))
        .header(reqwest::header::CONTENT_TYPE, content_type)
        .body(body)
        .send()
        .await
        .context("Cannot reach Central; profile was not changed")?;
    if response.status() == reqwest::StatusCode::UNAUTHORIZED {
        return Err(SignInRequired.into());
    }
    if !response.status().is_success() {
        let error = response_json(response).await.unwrap_or_default();
        bail!(match error.get("error").and_then(Value::as_str) {
            Some("invalid_display_name") =>
                "Display name must contain 1–64 characters without control characters",
            Some("too_large") => "Photo is too large to upload",
            Some("invalid_image" | "unsupported_type") =>
                "Central could not read this photo; choose another PNG",
            Some("try_later") => "Too many profile changes or Central is busy; retry shortly",
            _ => "Central could not update your profile; retry shortly",
        });
    }
    let value = response_json(response).await?;
    let user = summary(&value, identity, false)?;
    update_summary(identity, &stored, user.clone(), None)?;
    Ok(user)
}

fn validate_proof(value: &Value, identity: &Identity) -> Result<Vec<u8>> {
    let proof = value
        .get("account_proof")
        .context("Missing Central account proof")?;
    let claims = hex::decode(field(proof, "claims")?).context("Invalid account proof")?;
    ensure!(claims.len() <= 4096, "Account proof too large");
    let claim: Value = serde_json::from_slice(&claims)?;
    ensure!(
        field(&claim, "public_key")? == identity.pubkey_hex,
        "Central proof belongs to another local identity"
    );
    ensure!(
        field(&claim, "audience")? == "vnox-gateway"
            && claim.get("version").and_then(Value::as_u64) == Some(1),
        "Invalid Central proof audience or version"
    );
    ensure!(
        uuid::Uuid::parse_str(field(&claim, "subject")?).is_ok()
            && uuid::Uuid::parse_str(field(&claim, "issuer")?).is_ok(),
        "Invalid Central proof identity"
    );
    let issued = claim
        .get("issued_at")
        .and_then(Value::as_i64)
        .context("Missing proof issue time")?;
    let expires = claim
        .get("expires_at")
        .and_then(Value::as_i64)
        .context("Missing proof expiry")?;
    ensure!(
        issued <= now()
            && expires > now()
            && expires
                .checked_sub(issued)
                .is_some_and(|ttl| ttl > 0 && ttl <= 600),
        "Central account proof expired or has invalid lifetime"
    );
    ensure!(
        hex::decode(field(proof, "signature")?).is_ok_and(|s| s.len() == 64),
        "Invalid account proof signature encoding"
    );
    let bytes = serde_json::to_vec(proof)?;
    ensure!(bytes.len() <= 8192, "Account proof too large");
    Ok(bytes)
}

fn path() -> PathBuf {
    dirs::data_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("vnox")
        .join("account")
        .join("central.json")
}
fn load(identity: &Identity) -> Result<Option<StoredAccount>> {
    load_at(&path(), identity)
}
fn load_at(account_path: &std::path::Path, identity: &Identity) -> Result<Option<StoredAccount>> {
    let file = match std::fs::File::open(account_path) {
        Ok(f) => f,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.into()),
    };
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        ensure!(
            file.metadata()?.permissions().mode() & 0o077 == 0,
            "Central account credentials must use private 0600 permissions"
        );
    }
    ensure!(
        file.metadata()?.len() <= MAX_RESPONSE as u64,
        "Account credentials too large"
    );
    let stored: StoredAccount =
        serde_json::from_reader(file).context("Invalid saved Central account; sign in again")?;
    ensure!(stored.version == 1, "Unsupported account credentials");
    if stored.public_key != identity.pubkey_hex {
        return Ok(None);
    }
    Ok(Some(stored))
}
fn save(stored: &StoredAccount) -> Result<()> {
    let _guard = STORE_LOCK
        .lock()
        .map_err(|_| anyhow::anyhow!("Account state is unavailable"))?;
    save_unlocked(stored)?;
    enrollment_changed();
    Ok(())
}
fn save_unlocked(stored: &StoredAccount) -> Result<()> {
    save_at(&path(), stored)
}
fn save_at(path: &std::path::Path, stored: &StoredAccount) -> Result<()> {
    let directory = path.parent().context("Missing credential directory")?;
    let mut builder = std::fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder.create(directory)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        ensure!(
            std::fs::metadata(directory)?.permissions().mode() & 0o077 == 0,
            "Central credential directory must use private 0700 permissions"
        );
    }
    let temporary = directory.join(format!("{}.tmp", uuid::Uuid::new_v4()));
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let result = (|| -> Result<()> {
        use std::io::Write;
        let mut file = options.open(&temporary)?;
        file.write_all(&serde_json::to_vec(stored)?)?;
        file.sync_all()?;
        std::fs::rename(&temporary, path)?;
        #[cfg(unix)]
        std::fs::File::open(directory)?.sync_all()?;
        Ok(())
    })();
    let _ = std::fs::remove_file(&temporary);
    result
}
fn clear() -> Result<()> {
    match std::fs::remove_file(path()) {
        Ok(()) => {
            enrollment_changed();
            Ok(())
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e.into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn response(identity: &Identity, issued: i64, expires: i64) -> Value {
        let claim = json!({"version":1,"issuer":uuid::Uuid::new_v4().to_string(),"subject":uuid::Uuid::new_v4().to_string(),"public_key":identity.pubkey_hex,"audience":"vnox-gateway","issued_at":issued,"expires_at":expires});
        json!({"account_proof":{"claims":hex::encode(serde_json::to_vec(&claim).unwrap()),"signature":"00".repeat(64)}})
    }
    #[test]
    fn refreshed_website_avatar_is_persisted_and_stale_enrollment_cannot_restore_it() {
        let identity = crate::identity::generate("profile");
        let directory =
            std::env::temp_dir().join(format!("vnox-profile-test-{}", uuid::Uuid::new_v4()));
        let path = directory.join("central.json");
        let original = StoredAccount {
            version: 1,
            public_key: identity.pubkey_hex.clone(),
            refresh_secret: "01".repeat(32),
            user: AccountSummary {
                user_id: uuid::Uuid::new_v4().to_string(),
                handle: "profile".into(),
                display_name: "Old Name".into(),
                avatar_url: Some("/v1/avatars/old".into()),
                profile_complete: false,
            },
        };
        save_at(&path, &original).unwrap();
        let mut fresh = original.user.clone();
        fresh.avatar_url = Some("/v1/avatars/new".into());
        fresh.display_name = "New Name".into();
        update_summary_at(&path, &identity, &original, fresh.clone()).unwrap();
        assert_eq!(load_at(&path, &identity).unwrap().unwrap().user, fresh);
        let mut replacement = original;
        replacement.refresh_secret = "02".repeat(32);
        save_at(&path, &replacement).unwrap();
        let mut old_request = replacement.user.clone();
        old_request.avatar_url = Some("/v1/avatars/stale".into());
        let mut stale = StoredAccount {
            version: 1,
            public_key: identity.pubkey_hex.clone(),
            refresh_secret: "01".repeat(32),
            user: replacement.user.clone(),
        };
        assert!(update_summary_at(&path, &identity, &stale, old_request.clone()).is_err());
        assert_eq!(
            load_at(&path, &identity).unwrap().unwrap().user,
            replacement.user
        );
        stale.refresh_secret = replacement.refresh_secret;
        std::fs::remove_file(&path).unwrap();
        assert!(update_summary_at(&path, &identity, &stale, old_request).is_err());
        assert!(
            !path.exists(),
            "sign-out must not be undone by late refresh"
        );
        std::fs::remove_dir(directory).unwrap();
    }
    #[test]
    fn queued_revocation_atomically_disables_admission_and_preserves_retry_secret() {
        let directory =
            std::env::temp_dir().join(format!("vnox-revoke-test-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir(&directory).unwrap();
        let active = directory.join("central.json");
        std::fs::write(&active, b"retry secret").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&active, std::fs::Permissions::from_mode(0o600)).unwrap();
        }
        let tombstone = queue_revocation(&active).unwrap();
        assert!(!active.exists());
        assert_eq!(std::fs::read(&tombstone).unwrap(), b"retry secret");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                std::fs::metadata(&tombstone).unwrap().permissions().mode() & 0o077,
                0
            );
        }
        std::fs::remove_file(tombstone).unwrap();
        std::fs::remove_dir(directory).unwrap();
    }
    #[test]
    fn rejects_other_identity_expiry_and_overlong_proof() {
        let identity = crate::identity::generate("test");
        let t = now();
        assert!(validate_proof(&response(&identity, t, t + 600), &identity).is_ok());
        assert!(
            validate_proof(
                &response(&identity, t, t + 600),
                &crate::identity::generate("other")
            )
            .is_err()
        );
        assert!(validate_proof(&response(&identity, t - 601, t - 1), &identity).is_err());
        assert!(validate_proof(&response(&identity, t, t + 601), &identity).is_err());
        assert!(validate_proof(&response(&identity, t + 60, t + 600), &identity).is_err());
    }
}
