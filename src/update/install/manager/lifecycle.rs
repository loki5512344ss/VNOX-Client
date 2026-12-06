//! Checking releases, restoring downloads and activating installations.

use std::path::PathBuf;
use std::sync::atomic::Ordering;

use super::{Candidate, InstallOutcome, UpdateManager, UpdatePhase};
use crate::update::UpdateError;
use crate::update::feed::manifest::{Manifest, parse_version};
use crate::update::feed::{self, keys};

impl UpdateManager {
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
