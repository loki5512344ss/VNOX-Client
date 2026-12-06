//! Update state and shared manager access.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

use self::config::UpdateConfig;
use crate::update::feed::CentralVersionSource;
use crate::update::feed::manifest::Artifact;
use crate::update::install::settings::UpdateSettings;
use crate::update::{LNEX_PROTOCOL, UpdateError};

pub mod config;
mod download;
mod lifecycle;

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
}
