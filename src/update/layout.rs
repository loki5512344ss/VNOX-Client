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

use serde::{Deserialize, Serialize};

use super::UpdateError;
use super::archive::{self, BINARY_NAME};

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
        let downloads_dir = dirs::data_local_dir()?.join("vnox/updates");
        if cfg!(windows) {
            Some(Layout {
                releases_dir: dirs::data_local_dir()?.join("vnox/releases"),
                launcher: std::env::current_exe().ok()?,
                downloads_dir,
                activation: Activation::StageForRestart,
            })
        } else {
            let home = dirs::home_dir()?;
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
    use super::super::archive::test_archives::single;
    use super::*;

    fn fixture(mode: Activation) -> (tempfile::TempDir, Layout) {
        let dir = tempfile::tempdir().unwrap();
        let layout = Layout {
            releases_dir: dir.path().join("lib/releases"),
            launcher: dir.path().join("bin/vnox-client"),
            downloads_dir: dir.path().join("dl"),
            activation: mode,
        };
        (dir, layout)
    }

    fn archive(dir: &Path, name: &str, body: &[u8]) -> PathBuf {
        let path = dir.join(name);
        std::fs::write(&path, single(BINARY_NAME, body)).unwrap();
        path
    }

    #[cfg(unix)]
    #[test]
    fn install_swaps_link_and_keeps_previous_then_rolls_back() {
        let (dir, layout) = fixture(Activation::SwapLink);
        let a1 = archive(dir.path(), "1.tgz", b"v1");
        let a2 = archive(dir.path(), "2.tgz", b"v2");
        layout.install_archive("0.1.0", &a1, 1000).unwrap();
        assert_eq!(std::fs::read(&layout.launcher).unwrap(), b"v1");
        layout.install_archive("0.2.0", &a2, 1000).unwrap();
        assert_eq!(std::fs::read(&layout.launcher).unwrap(), b"v2");
        let state = layout.state();
        assert!(
            state
                .previous
                .as_ref()
                .unwrap()
                .starts_with(layout.releases_dir.join("0.1.0"))
        );

        layout.rollback().unwrap();
        assert_eq!(std::fs::read(&layout.launcher).unwrap(), b"v1");
        // Rolling back again returns to the newer release.
        layout.rollback().unwrap();
        assert_eq!(std::fs::read(&layout.launcher).unwrap(), b"v2");
    }

    #[cfg(unix)]
    #[test]
    fn old_releases_are_pruned_but_current_and_previous_stay() {
        let (dir, layout) = fixture(Activation::SwapLink);
        for (i, v) in ["0.1.0", "0.2.0", "0.3.0"].iter().enumerate() {
            let a = archive(dir.path(), &format!("{i}.tgz"), v.as_bytes());
            layout.install_archive(v, &a, 1000).unwrap();
        }
        assert!(!layout.releases_dir.join("0.1.0").exists());
        assert!(layout.releases_dir.join("0.2.0").exists());
        assert!(layout.releases_dir.join("0.3.0").exists());
    }

    #[cfg(unix)]
    #[test]
    fn plain_file_launcher_is_preserved_for_rollback() {
        let (dir, layout) = fixture(Activation::SwapLink);
        std::fs::create_dir_all(layout.launcher.parent().unwrap()).unwrap();
        std::fs::write(&layout.launcher, b"legacy").unwrap();
        let a = archive(dir.path(), "1.tgz", b"new");
        layout.install_archive("0.2.0", &a, 1000).unwrap();
        assert_eq!(std::fs::read(&layout.launcher).unwrap(), b"new");
        layout.rollback().unwrap();
        assert_eq!(std::fs::read(&layout.launcher).unwrap(), b"legacy");
    }

    #[cfg(unix)]
    #[test]
    fn failed_extraction_leaves_the_active_release_untouched() {
        let (dir, layout) = fixture(Activation::SwapLink);
        let a1 = archive(dir.path(), "1.tgz", b"v1");
        layout.install_archive("0.1.0", &a1, 1000).unwrap();
        let bad = dir.path().join("bad.tgz");
        std::fs::write(&bad, single("../evil", b"x")).unwrap();
        assert!(layout.install_archive("0.2.0", &bad, 1000).is_err());
        assert_eq!(std::fs::read(&layout.launcher).unwrap(), b"v1");
        assert!(!layout.releases_dir.join("0.2.0").exists());
        let leftovers: Vec<_> = std::fs::read_dir(&layout.releases_dir)
            .unwrap()
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().starts_with(".staging"))
            .collect();
        assert!(leftovers.is_empty());
    }

    #[test]
    fn rollback_without_previous_is_an_error() {
        let (_dir, layout) = fixture(Activation::SwapLink);
        assert!(matches!(
            layout.rollback(),
            Err(UpdateError::NoPreviousRelease)
        ));
    }

    #[test]
    fn version_must_not_be_a_path() {
        let (dir, layout) = fixture(Activation::SwapLink);
        let a = archive(dir.path(), "1.tgz", b"x");
        assert!(layout.install_archive("../../x", &a, 1000).is_err());
    }

    #[test]
    fn windows_style_install_stages_then_swaps_on_start() {
        let (dir, layout) = fixture(Activation::StageForRestart);
        std::fs::create_dir_all(layout.launcher.parent().unwrap()).unwrap();
        std::fs::write(&layout.launcher, b"old").unwrap();
        let a = archive(dir.path(), "1.tgz", b"new");
        layout.install_archive("0.2.0", &a, 1000).unwrap();
        // Nothing replaced yet: the running executable stays as it is.
        assert_eq!(std::fs::read(&layout.launcher).unwrap(), b"old");
        assert!(layout.state().pending.is_some());

        assert!(layout.apply_pending().unwrap());
        assert_eq!(std::fs::read(&layout.launcher).unwrap(), b"new");
        let state = layout.state();
        assert!(state.pending.is_none());
        assert_eq!(std::fs::read(state.previous.unwrap()).unwrap(), b"old");
        assert!(!layout.apply_pending().unwrap());
    }

    #[test]
    fn windows_style_rollback_stages_previous() {
        let (dir, layout) = fixture(Activation::StageForRestart);
        std::fs::create_dir_all(layout.launcher.parent().unwrap()).unwrap();
        std::fs::write(&layout.launcher, b"old").unwrap();
        let a = archive(dir.path(), "1.tgz", b"new");
        layout.install_archive("0.2.0", &a, 1000).unwrap();
        layout.apply_pending().unwrap();
        layout.rollback().unwrap();
        assert!(layout.apply_pending().unwrap());
        assert_eq!(std::fs::read(&layout.launcher).unwrap(), b"old");
    }
}
