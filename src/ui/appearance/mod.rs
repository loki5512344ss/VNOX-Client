pub mod bindings;
pub mod catalog;
mod css;
pub mod files;
mod storage;

pub use bindings::restore as bindings_restore;
pub use bindings::{apply_unlock, wire};
pub use catalog::BUILTIN_THEME_IDS;
pub use css::{MAX_CSS_BYTES, parse_css};
pub use storage::{AppearancePreferences, config_directory, default_theme_path};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rgba(pub u8, pub u8, pub u8, pub u8);

impl Rgba {
    pub fn color(self) -> slint::Color {
        slint::Color::from_argb_u8(self.3, self.0, self.1, self.2)
    }

    pub fn css(self) -> String {
        if self.3 == 255 {
            format!("#{:02x}{:02x}{:02x}", self.0, self.1, self.2)
        } else {
            format!("#{:02x}{:02x}{:02x}{:02x}", self.0, self.1, self.2, self.3)
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct ThemeSpec {
    pub colors: [Rgba; 17],
    pub font_size: f32,
    /// Layout style identifier: `minimal` or `modern`.
    pub style: String,
}

/// Stable persisted interface-style identifiers.
pub const STYLE_IDS: [&str; 2] = ["minimal", "modern"];

pub const COLOR_TOKENS: [&str; 17] = [
    "--vnox-bg",
    "--vnox-surface",
    "--vnox-rail",
    "--vnox-hover",
    "--vnox-elevated",
    "--vnox-input",
    "--vnox-selected",
    "--vnox-border",
    "--vnox-accent",
    "--vnox-text",
    "--vnox-text-secondary",
    "--vnox-text-muted",
    "--vnox-text-disabled",
    "--vnox-danger",
    "--vnox-success",
    "--vnox-warning",
    "--vnox-link",
];

impl ThemeSpec {
    pub fn builtin(id: &str) -> Self {
        Self {
            colors: catalog::colors(id),
            font_size: 16.0,
            style: "minimal".into(),
        }
    }

    pub fn is_light(&self) -> bool {
        let c = self.colors[0];
        (u32::from(c.0) * 299 + u32::from(c.1) * 587 + u32::from(c.2) * 114) > 150_000
    }

    pub fn to_css(&self) -> String {
        let mut css = String::from(":root {\n");
        for (name, value) in COLOR_TOKENS.iter().zip(self.colors) {
            css.push_str(&format!("  {name}: {};\n", value.css()));
        }
        css.push_str(&format!("  --vnox-font-size: {}px;\n}}\n", self.font_size));
        css
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/ui/appearance/mod/tests.rs"]
mod tests;
