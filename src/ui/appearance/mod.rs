mod bindings;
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
    pub colors: [Rgba; 15],
    pub font_size: f32,
}

pub const COLOR_TOKENS: [&str; 15] = [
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
];

impl ThemeSpec {
    pub fn builtin(mode: &str) -> Self {
        let values = match mode {
            "light" => [
                "#f5f4f2",
                "#eae8e5",
                "#dedbd6",
                "#dfdcd7",
                "#efede9",
                "#ffffff",
                "#d8d3cb",
                "#0000001c",
                "#78552d",
                "#292622",
                "#514b44",
                "#6b645e",
                "#756d65",
                "#b43731",
                "#3e704d",
            ],
            "black" => [
                "#090909",
                "#111111",
                "#000000",
                "#262626",
                "#181818",
                "#202020",
                "#303030",
                "#ffffff1c",
                "#d5b58a",
                "#f0eeee",
                "#c3bdb7",
                "#aba39b",
                "#948a80",
                "#ee948b",
                "#a8c1a4",
            ],
            _ => [
                "#272729",
                "#202022",
                "#151516",
                "#38383c",
                "#303033",
                "#343336",
                "#3a393c",
                "#ffffff12",
                "#d5b58a",
                "#e9e7e4",
                "#b8b4b1",
                "#aaa29b",
                "#85817f",
                "#e58b85",
                "#a8c1a4",
            ],
        };
        Self {
            colors: values.map(|s| css::parse_color(s).expect("built-in hex color")),
            font_size: 16.0,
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
