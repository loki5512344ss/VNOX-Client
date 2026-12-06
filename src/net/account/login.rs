use super::storage::{StoredAccount, clear, save};
use super::{
    AccountSummary, CENTRAL_ORIGIN, Duration, Identity, LoginEvent, PendingLogin, Result, Value,
    bail, ensure, field, hex, json, mpsc, now, post, response_json, retry_revocations,
    validate_key, validate_proof, watch,
};
use anyhow::Context;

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
