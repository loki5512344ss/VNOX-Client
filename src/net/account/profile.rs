use super::storage::{StoredAccount, load, path, update_summary_at};
use super::{
    AccountSummary, CENTRAL_ORIGIN, Context, Duration, Identity, PROFILE_REQUESTS, PROFILE_UPDATES,
    ProfileUpdate, Result, STORE_LOCK, SignInRequired, Value, bail, client, enrollment_epoch,
    ensure, field, hex, json, now, post, response_json, retry_revocations, validate_key,
};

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
        .header("x-vnox-signature", hex::encode(&signature.to_bytes()))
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

pub(crate) fn validate_proof(value: &Value, identity: &Identity) -> Result<Vec<u8>> {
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
