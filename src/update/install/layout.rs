//! On-disk release layout: atomic install, rollback and Windows swap-on-start.
//!
//! Linux layout (matches the existing install):
//!
//! ```text
//! ~/.local/bin/vnox-client            symlink to the active release binary
//! ~/.local/lib/vnox/releases/<version>/vnox-client
//! ~/.local/lib/vnox/releases/state.json   {current, previous, pending}
//! ```
//!
//! Installing builds the new release in a hidden staging directory, renames it into place, then
//! replaces the symlink with an atomic `rename`, so the launcher always points at a complete
//! binary. The release that was active stays on disk as `previous` for [`rollback`].
//! Profile and chat data live under the config and data directories and are never touched.
//!
//! On Windows a running executable cannot be replaced, so the new binary is only staged and
//! recorded as `pending`; [`apply_pending`] swaps it in at the next start.

use std::path::{Path, PathBuf};

use crate::util::platform::paths;
use serde::{Deserialize, Serialize};

use super::super::UpdateError;
use super::super::download::archive::{self, BINARY_NAME};

/// How a new release becomes the active one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Activation {
    /// Atomically repoint the launcher symlink (Unix).
    SwapLink,
    /// Stage only; swap the executable on the next start (Windows).
    StageForRestart,
}

/// Where releases, the launcher and downloads live.
#[derive(Clone, Debug)]
pub struct Layout {
    pub releases_dir: PathBuf,
    /// Symlink (Unix) or the executable itself (Windows) that starts the client.
    pub launcher: PathBuf,
    /// Verified downloads waiting for installation.
    pub downloads_dir: PathBuf,
    pub activation: Activation,
}

/// What the layout knows about releases, stored next to them.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct InstallState {
    pub current: Option<PathBuf>,
    pub previous: Option<PathBuf>,
    pub pending: Option<PathBuf>,
}

impl Layout {
    /// The default per-user layout for this platform.
    pub fn user_default() -> Option<Layout> {
        let downloads_dir = paths::data_local_dir()?.join("vnox/updates");
        if cfg!(windows) {
            Some(Layout {
                releases_dir: paths::data_local_dir()?.join("vnox/releases"),
                launcher: std::env::current_exe().ok()?,
                downloads_dir,
                activation: Activation::StageForRestart,
            })
        } else {
            let home = paths::home_dir()?;
            Some(Layout {
                releases_dir: home.join(".local/lib/vnox/releases"),
                launcher: home.join(".local/bin/vnox-client"),
                downloads_dir,
                activation: Activation::SwapLink,
            })
        }
    }

    fn state_path(&self) -> PathBuf {
        self.releases_dir.join("state.json")
    }

    /// Reads the install state; a missing or unreadable file means nothing is recorded.
    pub fn state(&self) -> InstallState {
        std::fs::read(self.state_path())
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default()
    }

    fn save_state(&self, state: &InstallState) -> Result<(), UpdateError> {
        let bytes = serde_json::to_vec_pretty(state).map_err(|e| UpdateError::Io(e.to_string()))?;
        write_atomic(&self.state_path(), &bytes)
    }

    /// Extracts `archive` as release `version` and makes it the active (or pending) release.
    /// `max_binary_bytes` bounds the extracted binary.
    pub fn install_archive(
        &self,
        version: &str,
        archive_path: &Path,
        max_binary_bytes: u64,
    ) -> Result<PathBuf, UpdateError> {
        validate_version_dir(version)?;
        std::fs::create_dir_all(&self.releases_dir).map_err(UpdateError::io)?;
        let final_dir = self.releases_dir.join(version);
        let state = self.state();
        let in_use = [&state.current, &state.previous, &state.pending]
            .into_iter()
            .flatten()
            .any(|path| path.starts_with(&final_dir));
        if in_use {
            return Err(UpdateError::AlreadyInstalled);
        }
        let staging = self
            .releases_dir
            .join(format!(".staging-{version}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&staging);
        std::fs::create_dir(&staging).map_err(UpdateError::io)?;
        let built = (|| {
            archive::extract_binary(
                archive_path,
                BINARY_NAME,
                &staging.join(BINARY_NAME),
                max_binary_bytes,
            )?;
            // A leftover directory from an interrupted install is replaced.
            if final_dir.exists() {
                std::fs::remove_dir_all(&final_dir).map_err(UpdateError::io)?;
            }
            std::fs::rename(&staging, &final_dir).map_err(UpdateError::io)
        })();
        if let Err(error) = built {
            let _ = std::fs::remove_dir_all(&staging);
            return Err(error);
        }
        let binary = final_dir.join(BINARY_NAME);
        self.activate(&binary)?;
        self.prune();
        Ok(binary)
    }

    /// Makes `target` the active release (or the pending one, for the restart mode).
    fn activate(&self, target: &Path) -> Result<(), UpdateError> {
        let mut state = self.state();
        match self.activation {
            Activation::StageForRestart => {
                state.pending = Some(target.to_path_buf());
            }
            Activation::SwapLink => {
                let old = self.current_target();
                swap_link(target, &self.launcher)?;
                if let Some(old) = old.filter(|old| old != target) {
                    state.previous = Some(old);
                }
                state.current = Some(target.to_path_buf());
            }
        }
        self.save_state(&state)
    }

    /// The binary the launcher points at now, if it can be determined.
    fn current_target(&self) -> Option<PathBuf> {
        match std::fs::symlink_metadata(&self.launcher) {
            Ok(meta) if meta.file_type().is_symlink() => std::fs::read_link(&self.launcher).ok(),
            Ok(meta) if meta.is_file() => {
                // A plain file (not a symlink): keep a copy so it can be rolled back to.
                let legacy = self.releases_dir.join("legacy").join(BINARY_NAME);
                std::fs::create_dir_all(legacy.parent()?).ok()?;
                std::fs::copy(&self.launcher, &legacy).ok()?;
                Some(legacy)
            }
            _ => None,
        }
    }

    /// Switches back to the previous release. Rolling back twice returns to the newer one.
    pub fn rollback(&self) -> Result<PathBuf, UpdateError> {
        let state = self.state();
        let previous = state.previous.ok_or(UpdateError::NoPreviousRelease)?;
        if !previous.is_file() {
            return Err(UpdateError::NoPreviousRelease);
        }
        self.activate(&previous)?;
        Ok(previous)
    }

    /// Windows start-up step: swaps a staged binary over the launcher. Returns true when a swap
    /// happened and the process should restart into the new binary.
    pub fn apply_pending(&self) -> Result<bool, UpdateError> {
        let mut state = self.state();
        let Some(pending) = state.pending.clone() else {
            return Ok(false);
        };
        if !pending.is_file() {
            state.pending = None;
            self.save_state(&state)?;
            return Ok(false);
        }
        let sibling = |suffix: &str| {
            let mut name = self.launcher.as_os_str().to_owned();
            name.push(suffix);
            PathBuf::from(name)
        };
        let (fresh, swap, backup) = (sibling(".new"), sibling(".swap"), sibling(".old"));
        let _ = std::fs::remove_file(&fresh);
        std::fs::copy(&pending, &fresh).map_err(UpdateError::io)?;
        if self.launcher.exists() {
            std::fs::rename(&self.launcher, &swap).map_err(UpdateError::io)?;
            if let Err(error) = std::fs::rename(&fresh, &self.launcher) {
                // Put the running executable back so the client can still start.
                let _ = std::fs::rename(&swap, &self.launcher);
                return Err(UpdateError::io(error));
            }
            let _ = std::fs::remove_file(&backup);
            std::fs::rename(&swap, &backup).map_err(UpdateError::io)?;
            state.previous = Some(backup);
        } else {
            std::fs::rename(&fresh, &self.launcher).map_err(UpdateError::io)?;
        }
        state.current = Some(self.launcher.clone());
        state.pending = None;
        self.save_state(&state)?;
        Ok(true)
    }

    /// Deletes old version directories, keeping the current, previous and pending releases.
    /// Directories whose names are not plain versions are left alone.
    fn prune(&self) {
        let state = self.state();
        let keep: Vec<&PathBuf> = [&state.current, &state.previous, &state.pending]
            .into_iter()
            .flatten()
            .collect();
        let Ok(entries) = std::fs::read_dir(&self.releases_dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let is_version = entry
                .file_name()
                .to_str()
                .is_some_and(|name| semver::Version::parse(name).is_ok());
            if is_version && path.is_dir() && !keep.iter().any(|kept| kept.starts_with(&path)) {
                let _ = std::fs::remove_dir_all(&path);
            }
        }
    }
}

/// A version used as a directory name must be a plain semver, never a path.
fn validate_version_dir(version: &str) -> Result<(), UpdateError> {
    if semver::Version::parse(version).is_err() || version.contains(['/', '\\']) {
        return Err(UpdateError::Manifest(format!(
            "invalid version `{version}`"
        )));
    }
    Ok(())
}

fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), UpdateError> {
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, bytes).map_err(UpdateError::io)?;
    std::fs::rename(&tmp, path).map_err(UpdateError::io)
}

#[cfg(unix)]
fn swap_link(target: &Path, launcher: &Path) -> Result<(), UpdateError> {
    if let Some(parent) = launcher.parent() {
        std::fs::create_dir_all(parent).map_err(UpdateError::io)?;
    }
    let tmp = launcher.with_file_name(".vnox-client.swap");
    let _ = std::fs::remove_file(&tmp);
    std::os::unix::fs::symlink(target, &tmp).map_err(UpdateError::io)?;
    std::fs::rename(&tmp, launcher).map_err(|error| {
        let _ = std::fs::remove_file(&tmp);
        UpdateError::io(error)
    })
}

#[cfg(not(unix))]
fn swap_link(_target: &Path, _launcher: &Path) -> Result<(), UpdateError> {
    Err(UpdateError::Io("link swap is not supported here".into()))
}

#[cfg(test)]
mod tests {
    include!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/unit/update__layout__tests.rs"
    ));
}
