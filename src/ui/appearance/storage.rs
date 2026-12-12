use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use vnox_client::util::platform::paths;

use super::{BUILTIN_THEME_IDS, MAX_CSS_BYTES, ThemeSpec, files, parse_css};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct AppearancePreferences {
    pub mode: String,
    pub custom_css: String,
    pub font_size: f32,
    /// Layout style: `minimal` (flat, default) or `modern` (carded).
    pub style: String,
    /// Switch between `dark_theme` and `light_theme` with the system colour scheme.
    pub follow_system: bool,
    pub dark_theme: String,
    pub light_theme: String,
    /// Last palette that loaded correctly, shown while a theme file is broken.
    pub snapshot_css: String,
}

/// A palette ready to apply, with the reason if a theme file could not be used.
#[derive(Debug)]
pub struct Resolved {
    pub spec: ThemeSpec,
    pub warning: Option<String>,
}

impl Default for AppearancePreferences {
    fn default() -> Self {
        Self {
            mode: "black".into(),
            custom_css: ThemeSpec::builtin("black").to_css(),
            font_size: 16.0,
            style: "minimal".into(),
            follow_system: false,
            dark_theme: "black".into(),
            light_theme: "light".into(),
            snapshot_css: String::new(),
        }
    }
}

/// The client's configuration directory (`$XDG_CONFIG_HOME/vnox` on Linux).
pub fn config_directory() -> PathBuf {
    paths::config_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("vnox")
}

pub fn default_theme_path() -> PathBuf {
    config_directory().join("custom-theme.css")
}

impl AppearancePreferences {
    pub fn load() -> Self {
        Self::load_from(&config_directory().join("appearance.json")).unwrap_or_default()
    }

    fn load_from(path: &Path) -> anyhow::Result<Self> {
        let prefs: Self = serde_json::from_slice(&std::fs::read(path)?)?;
        prefs.resolve().map_err(anyhow::Error::msg)?;
        if prefs.custom_css.len() > MAX_CSS_BYTES {
            anyhow::bail!("Theme file is too large");
        }
        Ok(prefs)
    }

    /// The theme identifier in use for the given system colour scheme.
    pub fn active_theme(&self, system_light: bool) -> &str {
        if !self.follow_system {
            &self.mode
        } else if system_light {
            &self.light_theme
        } else {
            &self.dark_theme
        }
    }

    pub fn resolve(&self) -> Result<ThemeSpec, String> {
        self.resolve_in(Some(&config_directory()), false)
            .map(|resolved| resolved.spec)
    }

    /// Resolves the active theme, reading theme files from `directory`.
    ///
    /// Invalid preferences are an error. A missing or broken theme file is not:
    /// the last good palette is returned together with a warning.
    pub fn resolve_in(
        &self,
        directory: Option<&Path>,
        system_light: bool,
    ) -> Result<Resolved, String> {
        let known = |id: &str| BUILTIN_THEME_IDS.contains(&id) || files::is_reference(id);
        if !(self.mode == "custom" || known(&self.mode))
            || !known(&self.dark_theme)
            || !known(&self.light_theme)
        {
            return Err(crate::ui::i18n::text("Unknown theme."));
        }
        if !self.font_size.is_finite() || !(12.0..=22.0).contains(&self.font_size) {
            return Err(crate::ui::i18n::text(
                "Text size must be between 12px and 22px.",
            ));
        }
        if !super::STYLE_IDS.contains(&self.style.as_str()) {
            return Err(crate::ui::i18n::text("Unknown interface style."));
        }
        let id = self.active_theme(system_light);
        let (mut spec, warning) = if id == "custom" {
            (parse_css(&self.custom_css)?, None)
        } else if files::is_reference(id) {
            match files::load(directory, id) {
                Ok((_, spec)) => (spec, None),
                Err(error) => (
                    parse_css(&self.snapshot_css).unwrap_or_else(|_| ThemeSpec::builtin("black")),
                    Some(error),
                ),
            }
        } else {
            (ThemeSpec::builtin(id), None)
        };
        spec.font_size = self.font_size;
        spec.style = self.style.clone();
        Ok(Resolved { spec, warning })
    }

    pub fn save(&self) -> anyhow::Result<()> {
        self.save_to(&config_directory().join("appearance.json"))
    }

    fn save_to(&self, path: &Path) -> anyhow::Result<()> {
        self.resolve().map_err(anyhow::Error::msg)?;
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let temporary = path.with_extension(format!("{}.tmp", uuid::Uuid::new_v4()));
        std::fs::write(&temporary, serde_json::to_vec_pretty(self)?)?;
        if let Err(error) = std::fs::rename(&temporary, path) {
            let _ = std::fs::remove_file(&temporary);
            return Err(error.into());
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/ui/appearance/storage/tests.rs"]
mod tests;
