//! Persisted updater preferences.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// Updater preferences, stored as `update.json` in the config directory.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct UpdateSettings {
    /// Check and download in the background; install on the next start.
    pub auto_update: bool,
}

impl Default for UpdateSettings {
    fn default() -> Self {
        Self { auto_update: true }
    }
}

/// Default location of the settings file.
pub fn default_path() -> PathBuf {
    dirs::config_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("vnox/update.json")
}

impl UpdateSettings {
    /// Loads settings; a missing or damaged file yields the defaults.
    pub fn load(path: &Path) -> Self {
        std::fs::read(path)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default()
    }

    /// Saves settings atomically.
    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let tmp = path.with_extension("tmp");
        std::fs::write(&tmp, serde_json::to_vec_pretty(self)?)?;
        std::fs::rename(&tmp, path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_to_auto_update_and_round_trips() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("sub/update.json");
        assert!(UpdateSettings::load(&path).auto_update);
        UpdateSettings { auto_update: false }.save(&path).unwrap();
        assert!(!UpdateSettings::load(&path).auto_update);
        std::fs::write(&path, b"garbage").unwrap();
        assert!(UpdateSettings::load(&path).auto_update);
    }
}
