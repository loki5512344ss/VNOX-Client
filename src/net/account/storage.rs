use super::{
    AccountSummary, Context, Deserialize, Identity, MAX_RESPONSE, PathBuf, Result, STORE_LOCK,
    Serialize, SignInRequired, enrollment_changed, ensure, json, paths, post,
};

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct StoredAccount {
    pub(super) version: u32,
    pub(super) public_key: String,
    pub(super) refresh_secret: String,
    pub(super) user: AccountSummary,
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
pub(super) fn queue_revocation(active: &std::path::Path) -> Result<PathBuf> {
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

pub(super) fn update_summary_at(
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

pub(super) fn path() -> PathBuf {
    paths::data_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("vnox")
        .join("account")
        .join("central.json")
}
pub(super) fn load(identity: &Identity) -> Result<Option<StoredAccount>> {
    load_at(&path(), identity)
}
pub(super) fn load_at(
    account_path: &std::path::Path,
    identity: &Identity,
) -> Result<Option<StoredAccount>> {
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
pub(super) fn save(stored: &StoredAccount) -> Result<()> {
    let _guard = STORE_LOCK
        .lock()
        .map_err(|_| anyhow::anyhow!("Account state is unavailable"))?;
    save_unlocked(stored)?;
    enrollment_changed();
    Ok(())
}
pub(super) fn save_unlocked(stored: &StoredAccount) -> Result<()> {
    save_at(&path(), stored)
}
pub(super) fn save_at(path: &std::path::Path, stored: &StoredAccount) -> Result<()> {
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
pub(super) fn clear() -> Result<()> {
    match std::fs::remove_file(path()) {
        Ok(()) => {
            enrollment_changed();
            Ok(())
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e.into()),
    }
}
