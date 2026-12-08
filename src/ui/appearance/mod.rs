pub mod bindings;
mod css;
mod storage;

pub use bindings::restore as bindings_restore;
pub use bindings::{apply_unlock, wire};
pub use css::{MAX_CSS_BYTES, parse_css};
pub use storage::{AppearancePreferences, default_theme_path};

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

/// Stable persisted identifiers: six dark presets followed by six light presets.
pub const BUILTIN_THEME_IDS: [&str; 12] = [
    "black",
    "dark",
    "midnight",
    "pine",
    "aubergine",
    "espresso",
    "light",
    "mist",
    "glacier",
    "sage",
    "rose",
    "sand",
];

impl ThemeSpec {
    pub fn builtin(mode: &str) -> Self {
        let values = match mode {
            "black" => [
                "#090909", "#111111", "#000000", "#262626", "#181818", "#202020", "#303030",
                "#6e7380", "#d5b58a", "#f2f0f5", "#d0ccd6", "#a29ea8", "#85818b", "#ffb4b0",
                "#9ce3b7",
            ],
            "dark" => [
                "#292b31", "#1d1f25", "#121419", "#373b45", "#30343e", "#323641", "#3b4251",
                "#7d828c", "#d5b58a", "#f2f0f5", "#d4d0da", "#b2aeb9", "#8f8b96", "#ffb4b0",
                "#9ce3b7",
            ],
            "midnight" => [
                "#151f32", "#10192a", "#0b1220", "#293952", "#202e45", "#25334b", "#30425c",
                "#9099a6", "#9fc5ff", "#f8f6fa", "#e0dce5", "#ccc7d2", "#b9b2bf", "#ffb4b0",
                "#9ce3b7",
            ],
            "pine" => [
                "#172b26", "#11231e", "#0b1915", "#294139", "#20372f", "#253c34", "#304b40",
                "#9099a6", "#91d6af", "#f8f6fa", "#e0dce5", "#ccc7d2", "#b9b2bf", "#ffb4b0",
                "#9ce3b7",
            ],
            "aubergine" => [
                "#2a2031", "#211827", "#170f1c", "#42314b", "#36293f", "#3b2d45", "#493650",
                "#9099a6", "#dfb0eb", "#f8f6fa", "#e0dce5", "#ccc7d2", "#b9b2bf", "#ffb4b0",
                "#9ce3b7",
            ],
            "espresso" => [
                "#2d241f", "#241c17", "#1b140f", "#45372e", "#392d25", "#3e3129", "#4b3b30",
                "#9099a6", "#e8bd8d", "#f8f6fa", "#e0dce5", "#ccc7d2", "#b9b2bf", "#ffb4b0",
                "#9ce3b7",
            ],
            "light" => [
                "#f5f4f2", "#eae8e5", "#dedbd6", "#e2ddd6", "#ffffff", "#ffffff", "#d8d3cb",
                "#7a7580", "#76532b", "#28252c", "#45414b", "#5f5a66", "#6f6a75", "#a32436",
                "#28613b",
            ],
            "mist" => [
                "#f2f3f7", "#e7e9f0", "#dadee9", "#dce0ec", "#eceef5", "#ffffff", "#cfd5e5",
                "#737078", "#43578c", "#28252c", "#39353e", "#514c58", "#5d5663", "#a32436",
                "#28613b",
            ],
            "glacier" => [
                "#eff6fa", "#e0edf4", "#d1e3ee", "#d5e7f1", "#e8f2f8", "#ffffff", "#c8e0ec",
                "#737078", "#23617e", "#28252c", "#39353e", "#514c58", "#5d5663", "#a32436",
                "#28613b",
            ],
            "sage" => [
                "#f0f6ef", "#e2ecdf", "#d3e1ce", "#d7e6d2", "#e9f2e5", "#ffffff", "#cbdcc4",
                "#737078", "#3f653b", "#28252c", "#39353e", "#514c58", "#5d5663", "#a32436",
                "#28613b",
            ],
            "rose" => [
                "#faf2f4", "#f0e3e8", "#e7d4dc", "#ecd9e1", "#f6eaf0", "#ffffff", "#e3ccd6",
                "#737078", "#873e5a", "#28252c", "#39353e", "#514c58", "#5d5663", "#a32436",
                "#28613b",
            ],
            "sand" => [
                "#faf5e9", "#f0e7d3", "#e6d9bd", "#eadebf", "#f6eedc", "#ffffff", "#dfd0ae",
                "#737078", "#705018", "#28252c", "#39353e", "#514c58", "#5d5663", "#a32436",
                "#28613b",
            ],
            _ => return Self::builtin("black"),
        };
        let light = BUILTIN_THEME_IDS[6..].contains(&mode);
        let statuses = if light {
            ["#7a5200", "#2f5b9a"]
        } else {
            ["#f0c674", "#9fc5ff"]
        };
        Self {
            colors: std::array::from_fn(|index| {
                let value = if index < values.len() {
                    values[index]
                } else {
                    statuses[index - values.len()]
                };
                match css::parse_color(value) {
                    Ok(color) => color,
                    Err(error) => {
                        tracing::error!(%error, value, "invalid built-in theme color");
                        Rgba(0, 0, 0, 255)
                    }
                }
            }),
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
