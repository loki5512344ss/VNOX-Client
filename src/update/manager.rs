//! The update state machine: check, download and install as separate steps.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

use crate::util::encoding::hex;
use sha2::{Digest, Sha256};

use super::feed::{self, CentralVersionSource};
use super::http::{self, HttpPolicy, Url};
use super::layout::Layout;
use super::manifest::{Artifact, Manifest, parse_version};
use super::settings::UpdateSettings;
use super::{
    CHANNEL, CLIENT_VERSION, LNEX_PROTOCOL, RELEASE_HOST, RELEASE_REPO, UpdateError, keys,
};

const MANIFEST_FILE: &str = "manifest.json";
const SIGNATURE_FILE: &str = "manifest.json.sig";
const ARCHIVE_FILE: &str = "artifact.tar.gz";

/// Everything the updater needs to know about its environment.
#[derive(Clone, Debug)]
pub struct UpdateConfig {
    /// Gitea base URL, without a trailing slash.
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
            api_base: format!("https://{RELEASE_HOST}"),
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

/// Where the updater is in its flow.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UpdatePhase {
    Idle,
    Checking,
    UpToDate,
    Available {
        version: String,
    },
    Downloading {
        version: String,
    },
    /// Downloaded and verified; waiting to be installed.
    Ready {
        version: String,
    },
    /// Install requested during a voice session; it runs once the session ends.
    InstallDeferred {
        version: String,
    },
    Installing {
        version: String,
    },
    /// Installed; takes effect on the next start.
    Installed {
        version: String,
    },
    /// The installed version is older than the release's `min_version`.
    ManualInstallRequired {
        version: String,
    },
    Error(String),
}

/// A snapshot for the UI.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UpdateStatus {
    pub phase: UpdatePhase,
    pub installed_version: String,
    pub lnex_version: String,
    pub auto_update: bool,
    /// Latest version reported by the optional Central source. Advisory only.
    pub central_latest: Option<String>,
}

/// Result of [`UpdateManager::install`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InstallOutcome {
    Installed {
        version: String,
    },
    /// A voice session is active; the install runs when it ends.
    Deferred {
        version: String,
    },
}

struct Candidate {
    manifest_bytes: Vec<u8>,
    signature: Vec<u8>,
    version: String,
    artifact: Artifact,
}

struct Inner {
    phase: UpdatePhase,
    candidate: Option<Candidate>,
    staged: Option<(String, PathBuf)>,
    install_deferred: bool,
    central_latest: Option<String>,
    settings: UpdateSettings,
}

/// Drives updates. Share it as `Arc<UpdateManager>`; every method takes `&self`.
pub struct UpdateManager {
    cfg: UpdateConfig,
    inner: Mutex<Inner>,
    voice_active: AtomicBool,
    central: Option<Arc<dyn CentralVersionSource>>,
    settings_path: PathBuf,
    /// Serialises check, download and install so they never overlap.
    busy: tokio::sync::Mutex<()>,
}

impl UpdateManager {
    pub fn new(
        cfg: UpdateConfig,
        central: Option<Arc<dyn CentralVersionSource>>,
        settings_path: PathBuf,
    ) -> Arc<Self> {
        let settings = UpdateSettings::load(&settings_path);
        Arc::new(Self {
            cfg,
            inner: Mutex::new(Inner {
                phase: UpdatePhase::Idle,
                candidate: None,
                staged: None,
                install_deferred: false,
                central_latest: None,
                settings,
            }),
            voice_active: AtomicBool::new(false),
            central,
            settings_path,
            busy: tokio::sync::Mutex::new(()),
        })
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    fn set_phase(&self, phase: UpdatePhase) {
        self.lock().phase = phase;
    }

    fn fail<T>(&self, error: UpdateError) -> Result<T, UpdateError> {
        self.set_phase(UpdatePhase::Error(error.to_string()));
        Err(error)
    }

    pub fn status(&self) -> UpdateStatus {
        let inner = self.lock();
        UpdateStatus {
            phase: inner.phase.clone(),
            installed_version: self.cfg.installed_version.clone(),
            lnex_version: LNEX_PROTOCOL.to_string(),
            auto_update: inner.settings.auto_update,
            central_latest: inner.central_latest.clone(),
        }
    }

    pub fn auto_update(&self) -> bool {
        self.lock().settings.auto_update
    }

    /// Changes and persists the automatic update switch.
    pub fn set_auto_update(&self, enabled: bool) -> std::io::Result<()> {
        let settings = {
            let mut inner = self.lock();
            inner.settings.auto_update = enabled;
            inner.settings.clone()
        };
        settings.save(&self.settings_path)
    }

    /// Tells the updater whether a voice session is running. Installs never run during one.
    pub fn set_voice_active(&self, active: bool) {
        self.voice_active.store(active, Ordering::SeqCst);
    }

    /// True when an install was requested during a voice session and is still waiting.
    pub fn install_waiting(&self) -> bool {
        self.lock().install_deferred
    }

    /// Step 1: looks for a newer signed release. Nothing is downloaded.
    pub async fn check(&self) -> Result<UpdatePhase, UpdateError> {
        let _guard = self.busy.lock().await;
        self.set_phase(UpdatePhase::Checking);
        if let Some(central) = &self.central {
            // Advisory only; a failing Central never blocks the signed Gitea feed.
            let latest = central.latest_version().await.ok().flatten();
            self.lock().central_latest = latest;
        }
        match self.check_inner().await {
            Ok(phase) => {
                self.set_phase(phase.clone());
                Ok(phase)
            }
            Err(error) => self.fail(error),
        }
    }

    async fn check_inner(&self) -> Result<UpdatePhase, UpdateError> {
        if self.cfg.public_keys.iter().all(keys::is_placeholder) {
            return Err(UpdateError::NoReleaseKey);
        }
        let (bytes, signature) =
            feed::fetch_latest_manifest(&self.cfg.http, &self.cfg.api_base, &self.cfg.repo).await?;
        let manifest = Manifest::verify_and_parse(&self.cfg.public_keys, &bytes, &signature)?;
        let candidate = self.cfg.evaluate(&manifest)?;
        let Some(artifact) = candidate else {
            self.lock().candidate = None;
            return Ok(UpdatePhase::UpToDate);
        };
        let version = manifest.version.trim_start_matches('v').to_string();
        let installed = parse_version(&self.cfg.installed_version)?;
        if installed < manifest.min_version()? {
            self.lock().candidate = None;
            return Ok(UpdatePhase::ManualInstallRequired { version });
        }
        self.lock().candidate = Some(Candidate {
            manifest_bytes: bytes,
            signature,
            version: version.clone(),
            artifact,
        });
        Ok(UpdatePhase::Available { version })
    }

    /// Step 2: downloads and verifies the archive found by [`check`](Self::check).
    pub async fn download(&self) -> Result<UpdatePhase, UpdateError> {
        let _guard = self.busy.lock().await;
        let (version, artifact, manifest_bytes, signature) = {
            let inner = self.lock();
            match &inner.candidate {
                Some(c) => (
                    c.version.clone(),
                    c.artifact.clone(),
                    c.manifest_bytes.clone(),
                    c.signature.clone(),
                ),
                None => {
                    drop(inner);
                    return self.fail(UpdateError::NothingDownloaded);
                }
            }
        };
        self.set_phase(UpdatePhase::Downloading {
            version: version.clone(),
        });
        match self
            .download_inner(&version, &artifact, &manifest_bytes, &signature)
            .await
        {
            Ok(dir) => {
                let mut inner = self.lock();
                inner.staged = Some((version.clone(), dir));
                inner.phase = UpdatePhase::Ready { version };
                Ok(inner.phase.clone())
            }
            Err(error) => self.fail(error),
        }
    }

    async fn download_inner(
        &self,
        version: &str,
        artifact: &Artifact,
        manifest_bytes: &[u8],
        signature: &[u8],
    ) -> Result<PathBuf, UpdateError> {
        let dir = self.cfg.layout.downloads_dir.join(version);
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).map_err(UpdateError::io)?;
        let partial = dir.join(format!("{ARCHIVE_FILE}.part"));
        let result = self.fetch_archive(artifact, &partial).await;
        if let Err(error) = result {
            let _ = std::fs::remove_dir_all(&dir);
            return Err(error);
        }
        std::fs::write(dir.join(MANIFEST_FILE), manifest_bytes).map_err(UpdateError::io)?;
        std::fs::write(dir.join(SIGNATURE_FILE), signature).map_err(UpdateError::io)?;
        std::fs::rename(&partial, dir.join(ARCHIVE_FILE)).map_err(UpdateError::io)?;
        Ok(dir)
    }

    async fn fetch_archive(&self, artifact: &Artifact, partial: &Path) -> Result<(), UpdateError> {
        let mut file = std::fs::File::create(partial).map_err(UpdateError::io)?;
        let mut hasher = Sha256::new();
        let mut total = 0u64;
        http::fetch(&self.cfg.http, &artifact.url, artifact.size, &mut |chunk| {
            hasher.update(chunk);
            total += chunk.len() as u64;
            std::io::Write::write_all(&mut file, chunk).map_err(UpdateError::io)
        })
        .await?;
        file.sync_all().map_err(UpdateError::io)?;
        if total != artifact.size {
            return Err(UpdateError::SizeMismatch);
        }
        if hex::encode(&hasher.finalize()) != artifact.sha256 {
            return Err(UpdateError::HashMismatch);
        }
        Ok(())
    }

    /// Looks for a verified download left by an earlier run and makes it ready to install.
    /// Invalid or outdated leftovers are deleted. Returns the ready version, if any.
    pub fn restore_staged(&self) -> Option<String> {
        let entries = std::fs::read_dir(&self.cfg.layout.downloads_dir).ok()?;
        let mut best: Option<(semver::Version, String, PathBuf)> = None;
        for entry in entries.flatten() {
            let dir = entry.path();
            match self.cfg.verify_staged(&dir) {
                Ok((version, _)) => {
                    if let Ok(parsed) = parse_version(&version)
                        && best.as_ref().is_none_or(|(b, _, _)| parsed > *b)
                    {
                        best = Some((parsed, version, dir));
                        continue;
                    }
                    let _ = std::fs::remove_dir_all(&dir);
                }
                Err(_) => {
                    let _ = std::fs::remove_dir_all(&dir);
                }
            }
        }
        let (_, version, dir) = best?;
        let mut inner = self.lock();
        inner.staged = Some((version.clone(), dir));
        inner.phase = UpdatePhase::Ready {
            version: version.clone(),
        };
        Some(version)
    }

    /// Step 3: installs the verified download. During a voice session the install is deferred
    /// and runs from [`run_deferred`](Self::run_deferred) after the session ends.
    pub async fn install(&self) -> Result<InstallOutcome, UpdateError> {
        let _guard = self.busy.lock().await;
        let Some((version, dir)) = self.lock().staged.clone() else {
            return self.fail(UpdateError::NothingDownloaded);
        };
        if self.voice_active.load(Ordering::SeqCst) {
            let mut inner = self.lock();
            inner.install_deferred = true;
            inner.phase = UpdatePhase::InstallDeferred {
                version: version.clone(),
            };
            return Ok(InstallOutcome::Deferred { version });
        }
        self.install_now(version, dir).await
    }

    async fn install_now(
        &self,
        version: String,
        dir: PathBuf,
    ) -> Result<InstallOutcome, UpdateError> {
        self.lock().install_deferred = false;
        self.set_phase(UpdatePhase::Installing {
            version: version.clone(),
        });
        let cfg = self.cfg.clone();
        let (this_version, this_dir) = (version.clone(), dir.clone());
        let outcome = tokio::task::spawn_blocking(move || {
            let (verified_version, archive) = cfg.verify_staged(&this_dir)?;
            if verified_version != this_version {
                return Err(UpdateError::Manifest("staged version changed".into()));
            }
            cfg.layout
                .install_archive(&this_version, &archive, cfg.max_binary_bytes)
        })
        .await
        .unwrap_or_else(|error| Err(UpdateError::Io(error.to_string())));
        match outcome {
            Ok(_) => {
                let _ = std::fs::remove_dir_all(&dir);
                let mut inner = self.lock();
                inner.staged = None;
                inner.candidate = None;
                inner.phase = UpdatePhase::Installed {
                    version: version.clone(),
                };
                Ok(InstallOutcome::Installed { version })
            }
            Err(error) => self.fail(error),
        }
    }

    /// Runs an install that was deferred by a voice session, once the session is over.
    /// Returns `None` when nothing was waiting or voice is still active.
    pub async fn run_deferred(&self) -> Option<Result<InstallOutcome, UpdateError>> {
        if !self.install_waiting() || self.voice_active.load(Ordering::SeqCst) {
            return None;
        }
        Some(self.install().await)
    }

    /// Start-up step: swaps in a staged Windows binary (returns true when the process should
    /// restart), then restores a verified download. With automatic updates on, that download is
    /// installed now, before any voice session can exist.
    pub async fn startup(&self) -> bool {
        let restart = self.cfg.layout.apply_pending().unwrap_or(false);
        if self.restore_staged().is_some()
            && self.auto_update()
            && let Err(error) = self.install().await
        {
            tracing::warn!("startup update install failed: {error}");
        }
        restart
    }

    /// One background pass for automatic updates: check, then download. Never installs.
    pub async fn auto_pass(&self) {
        if !self.auto_update() {
            return;
        }
        match self.check().await {
            Ok(UpdatePhase::Available { .. }) => {
                if let Err(error) = self.download().await {
                    tracing::warn!("automatic update download failed: {error}");
                }
            }
            Ok(_) => {}
            Err(error) => tracing::warn!("automatic update check failed: {error}"),
        }
    }

    /// Switches back to the previous release. Takes effect on the next start.
    pub fn rollback(&self) -> Result<(), UpdateError> {
        self.cfg.layout.rollback().map(|_| ())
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
