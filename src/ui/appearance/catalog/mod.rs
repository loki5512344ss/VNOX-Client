//! Built-in themes: the twelve original VNOX palettes and palettes derived from
//! well-known open colour schemes (see `NOTICE`).
use std::sync::OnceLock;

use serde::Deserialize;

use super::Rgba;

mod derive;
mod own;

/// Stable persisted identifiers: twenty dark themes followed by twenty light ones.
pub const BUILTIN_THEME_IDS: [&str; 40] = [
    "black",
    "dark",
    "midnight",
    "pine",
    "aubergine",
    "espresso",
    "catppuccin-mocha",
    "catppuccin-macchiato",
    "gruvbox-dark",
    "nord",
    "tokyo-night",
    "rose-pine",
    "rose-pine-moon",
    "solarized-dark",
    "dracula",
    "everforest-dark",
    "kanagawa-wave",
    "one-dark",
    "flexoki-dark",
    "selenized-dark",
    "light",
    "mist",
    "glacier",
    "sage",
    "rose",
    "sand",
    "catppuccin-latte",
    "gruvbox-light",
    "solarized-light",
    "tokyo-night-light",
    "rose-pine-dawn",
    "everforest-light",
    "kanagawa-lotus",
    "one-light",
    "dracula-alucard",
    "flexoki-light",
    "selenized-light",
    "dayfox",
    "tomorrow",
    "melange-light",
];

/// Source colours of one third-party scheme, exactly as published upstream.
#[derive(Debug, Deserialize)]
pub struct Sourced {
    pub id: String,
    pub name: String,
    pub light: bool,
    pub bg: String,
    pub surface: String,
    pub rail: String,
    pub selected: String,
    pub text: String,
    pub secondary: String,
    pub muted: String,
    pub accent: String,
    pub red: String,
    pub green: String,
    pub yellow: String,
    pub blue: String,
}

pub fn sourced() -> &'static [Sourced] {
    static PALETTES: OnceLock<Vec<Sourced>> = OnceLock::new();
    PALETTES.get_or_init(|| {
        serde_json::from_str(include_str!("palettes.json")).unwrap_or_else(|error| {
            tracing::error!(%error, "could not load bundled palettes");
            Vec::new()
        })
    })
}

/// English display name of a built-in theme; empty for unknown identifiers.
pub fn name(id: &str) -> &'static str {
    sourced()
        .iter()
        .find(|palette| palette.id == id)
        .map_or_else(|| own::name(id), |palette| palette.name.as_str())
}

/// Colour tokens of a built-in theme. Unknown identifiers give the default one.
pub(super) fn colors(id: &str) -> [Rgba; 17] {
    sourced()
        .iter()
        .find(|palette| palette.id == id)
        .map_or_else(|| own::colors(id), derive::colors)
}

#[cfg(test)]
#[path = "../../../../tests/unit/ui/appearance/catalog/tests.rs"]
mod tests;
