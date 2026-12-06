use super::normalize_fingerprint;
use crate::util::platform::paths;
use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

/// How a server is trusted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TrustKind {
    /// Certificate SPKI SHA-256 must equal `spki_sha256`.
    Pin,
    /// Certificate must validate for the host name under the bundled public roots.
    Ca,
}

/// Stored trust for one `host:port`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServerRecord {
    pub trust: TrustKind,
    /// Lower-case hex SHA-256 of the certificate SPKI (only for `pin`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spki_sha256: Option<String>,
    /// Lower-case hex Ed25519 server identity, stored after the first authenticated handshake.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub identity: Option<String>,
    pub first_seen: i64,
}

#[derive(Default, Serialize, Deserialize)]
struct FileFormat {
    version: u32,
    servers: BTreeMap<String, ServerRecord>,
}

struct Inner {
    path: Option<PathBuf>,
    servers: BTreeMap<String, ServerRecord>,
}

/// Thread safe, file backed trust store (`<config dir>/vnox/known_servers.json`).
#[derive(Clone)]
pub struct TrustStore {
    inner: Arc<Mutex<Inner>>,
}

fn now_secs() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

impl TrustStore {
    /// `<config dir>/vnox/known_servers.json`.
    pub fn default_path() -> Option<PathBuf> {
        paths::config_dir().map(|p| p.join("vnox").join("known_servers.json"))
    }

    /// Load the default store. A missing or unreadable file yields an empty store: the user
    /// is asked again, trust is never granted implicitly.
    pub fn load_default() -> Self {
        match Self::default_path() {
            Some(path) => Self::load(path),
            None => Self::in_memory(),
        }
    }

    pub fn load(path: PathBuf) -> Self {
        let servers = match std::fs::read(&path) {
            Ok(bytes) => match serde_json::from_slice::<FileFormat>(&bytes) {
                Ok(file) if file.version == 1 => file.servers,
                Ok(file) => {
                    tracing::warn!(version = file.version, "unsupported trust store version");
                    BTreeMap::new()
                }
                Err(error) => {
                    tracing::warn!(%error, "trust store is corrupt, starting empty");
                    BTreeMap::new()
                }
            },
            Err(_) => BTreeMap::new(),
        };
        Self {
            inner: Arc::new(Mutex::new(Inner {
                path: Some(path),
                servers,
            })),
        }
    }

    /// A store that is never written to disk (tests, headless tools).
    pub fn in_memory() -> Self {
        Self {
            inner: Arc::new(Mutex::new(Inner {
                path: None,
                servers: BTreeMap::new(),
            })),
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Inner> {
        self.inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    pub fn get(&self, key: &str) -> Option<ServerRecord> {
        self.lock().servers.get(key).cloned()
    }

    /// Trust exactly this certificate fingerprint for `key` (replaces any previous record).
    pub fn pin(&self, key: &str, spki_sha256: &str) -> Result<()> {
        let fingerprint = normalize_fingerprint(spki_sha256)?;
        let mut inner = self.lock();
        inner.servers.insert(
            key.to_string(),
            ServerRecord {
                trust: TrustKind::Pin,
                spki_sha256: Some(fingerprint),
                identity: None,
                first_seen: now_secs(),
            },
        );
        Self::save(&inner)
    }

    /// Remember that `key` presented a certificate valid under the public roots.
    pub fn trust_public_ca(&self, key: &str) -> Result<()> {
        let mut inner = self.lock();
        if inner.servers.contains_key(key) {
            return Ok(());
        }
        inner.servers.insert(
            key.to_string(),
            ServerRecord {
                trust: TrustKind::Ca,
                spki_sha256: None,
                identity: None,
                first_seen: now_secs(),
            },
        );
        Self::save(&inner)
    }

    /// Store the authenticated server identity once.
    pub fn set_identity(&self, key: &str, identity_hex: &str) -> Result<()> {
        let mut inner = self.lock();
        let Some(record) = inner.servers.get_mut(key) else {
            return Ok(());
        };
        if record.identity.as_deref() == Some(identity_hex) {
            return Ok(());
        }
        if record.identity.is_some() {
            bail!("refusing to overwrite the stored server identity");
        }
        record.identity = Some(identity_hex.to_string());
        Self::save(&inner)
    }

    /// Delete the record. The next connection starts a fresh trust decision.
    pub fn forget(&self, key: &str) -> Result<()> {
        let mut inner = self.lock();
        if inner.servers.remove(key).is_some() {
            Self::save(&inner)?;
        }
        Ok(())
    }

    fn save(inner: &Inner) -> Result<()> {
        let Some(path) = &inner.path else {
            return Ok(());
        };
        let parent = path.parent().context("trust store path has no parent")?;
        std::fs::create_dir_all(parent)?;
        let bytes = serde_json::to_vec_pretty(&FileFormat {
            version: 1,
            servers: inner.servers.clone(),
        })?;
        write_private(path, &bytes)
    }
}

fn write_private(path: &Path, bytes: &[u8]) -> Result<()> {
    use std::io::Write;
    let temporary = path.with_extension(format!("tmp-{}", uuid::Uuid::new_v4()));
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let result = (|| -> Result<()> {
        let mut file = options.open(&temporary)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        std::fs::rename(&temporary, path)?;
        Ok(())
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&temporary);
    }
    result
}
