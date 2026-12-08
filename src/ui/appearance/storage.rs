use std::io::Read;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use vnox_client::util::platform::paths;

use super::{MAX_CSS_BYTES, ThemeSpec, parse_css};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct AppearancePreferences {
    pub mode: String,
    pub custom_css: String,
    pub font_size: f32,
    /// Layout style: `minimal` (flat, default) or `modern` (carded).
    pub style: String,
}

impl Default for AppearancePreferences {
    fn default() -> Self {
        Self {
            mode: "black".into(),
            custom_css: ThemeSpec::builtin("black").to_css(),
            font_size: 16.0,
            style: "minimal".into(),
        }
    }
}

fn config_directory() -> PathBuf {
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

    pub fn resolve(&self) -> Result<ThemeSpec, String> {
        if self.mode != "custom" && !super::BUILTIN_THEME_IDS.contains(&self.mode.as_str()) {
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
        let mut theme = if self.mode == "custom" {
            parse_css(&self.custom_css)?
        } else {
            ThemeSpec::builtin(&self.mode)
        };
        theme.font_size = self.font_size;
        theme.style = self.style.clone();
        Ok(theme)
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

fn check_css_path(path: &Path) -> Result<(), String> {
    if path
        .extension()
        .and_then(|s| s.to_str())
        .is_none_or(|ext| !ext.eq_ignore_ascii_case("css"))
    {
        return Err(crate::ui::i18n::text("Enter a file path ending in .css."));
    }
    Ok(())
}

pub fn import_css(path: &Path) -> Result<String, String> {
    check_css_path(path)?;
    let file = std::fs::File::open(path).map_err(|error| {
        crate::ui::i18n::format(
            "Could not open theme: {error}",
            &[("error", error.to_string())],
        )
    })?;
    let mut css = String::new();
    file.take(MAX_CSS_BYTES as u64 + 1)
        .read_to_string(&mut css)
        .map_err(|error| {
            crate::ui::i18n::format(
                "Could not read CSS: {error}",
                &[("error", error.to_string())],
            )
        })?;
    parse_css(&css)?;
    Ok(css)
}

pub fn export_css(path: &Path, theme: &ThemeSpec) -> Result<(), String> {
    check_css_path(path)?;
    // The path is explicitly provided by the local export action. No network I/O.
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent).map_err(|e| {
            crate::ui::i18n::format(
                "Could not create theme directory: {e}",
                &[("e", e.to_string())],
            )
        })?;
    }
    std::fs::write(path, theme.to_css()).map_err(|error| {
        crate::ui::i18n::format(
            "Could not save CSS: {error}",
            &[("error", error.to_string())],
        )
    })
}

#[cfg(test)]
#[path = "../../../tests/unit/ui/appearance/storage/tests.rs"]
mod tests;
