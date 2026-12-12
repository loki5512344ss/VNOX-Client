//! The original VNOX palettes, kept byte for byte so saved choices look the same.
use super::super::Rgba;
use super::super::css::parse_color;

const LIGHT: [&str; 6] = ["light", "mist", "glacier", "sage", "rose", "sand"];

pub(super) fn name(id: &str) -> &'static str {
    match id {
        "black" => "Mega-dark",
        "dark" => "Dark",
        "midnight" => "Midnight",
        "pine" => "Pine",
        "aubergine" => "Aubergine",
        "espresso" => "Espresso",
        "light" => "Light",
        "mist" => "Mist",
        "glacier" => "Glacier",
        "sage" => "Sage",
        "rose" => "Rose",
        "sand" => "Sand",
        _ => "",
    }
}

pub(super) fn colors(id: &str) -> [Rgba; 17] {
    let values = match id {
        "black" => [
            "#18181b", "#0f0f11", "#000000", "#2a2a2f", "#202024", "#232327", "#34343a", "#6e7380",
            "#d5b58a", "#f2f0f5", "#d0ccd6", "#a29ea8", "#85818b", "#ffb4b0", "#9ce3b7",
        ],
        "dark" => [
            "#292b31", "#1d1f25", "#121419", "#373b45", "#30343e", "#323641", "#3b4251", "#7d828c",
            "#d5b58a", "#f2f0f5", "#d4d0da", "#b2aeb9", "#8f8b96", "#ffb4b0", "#9ce3b7",
        ],
        "midnight" => [
            "#151f32", "#10192a", "#0b1220", "#293952", "#202e45", "#25334b", "#30425c", "#9099a6",
            "#9fc5ff", "#f8f6fa", "#e0dce5", "#ccc7d2", "#b9b2bf", "#ffb4b0", "#9ce3b7",
        ],
        "pine" => [
            "#172b26", "#11231e", "#0b1915", "#294139", "#20372f", "#253c34", "#304b40", "#9099a6",
            "#91d6af", "#f8f6fa", "#e0dce5", "#ccc7d2", "#b9b2bf", "#ffb4b0", "#9ce3b7",
        ],
        "aubergine" => [
            "#2a2031", "#211827", "#170f1c", "#42314b", "#36293f", "#3b2d45", "#493650", "#9099a6",
            "#dfb0eb", "#f8f6fa", "#e0dce5", "#ccc7d2", "#b9b2bf", "#ffb4b0", "#9ce3b7",
        ],
        "espresso" => [
            "#2d241f", "#241c17", "#1b140f", "#45372e", "#392d25", "#3e3129", "#4b3b30", "#9099a6",
            "#e8bd8d", "#f8f6fa", "#e0dce5", "#ccc7d2", "#b9b2bf", "#ffb4b0", "#9ce3b7",
        ],
        "light" => [
            "#f5f4f2", "#eae8e5", "#dedbd6", "#e2ddd6", "#ffffff", "#ffffff", "#d8d3cb", "#7a7580",
            "#76532b", "#28252c", "#45414b", "#5f5a66", "#6f6a75", "#a32436", "#28613b",
        ],
        "mist" => [
            "#f2f3f7", "#e7e9f0", "#dadee9", "#dce0ec", "#eceef5", "#ffffff", "#cfd5e5", "#737078",
            "#43578c", "#28252c", "#39353e", "#514c58", "#5d5663", "#a32436", "#28613b",
        ],
        "glacier" => [
            "#eff6fa", "#e0edf4", "#d1e3ee", "#d5e7f1", "#e8f2f8", "#ffffff", "#c8e0ec", "#737078",
            "#23617e", "#28252c", "#39353e", "#514c58", "#5d5663", "#a32436", "#28613b",
        ],
        "sage" => [
            "#f0f6ef", "#e2ecdf", "#d3e1ce", "#d7e6d2", "#e9f2e5", "#ffffff", "#cbdcc4", "#737078",
            "#3f653b", "#28252c", "#39353e", "#514c58", "#5d5663", "#a32436", "#28613b",
        ],
        "rose" => [
            "#faf2f4", "#f0e3e8", "#e7d4dc", "#ecd9e1", "#f6eaf0", "#ffffff", "#e3ccd6", "#737078",
            "#873e5a", "#28252c", "#39353e", "#514c58", "#5d5663", "#a32436", "#28613b",
        ],
        "sand" => [
            "#faf5e9", "#f0e7d3", "#e6d9bd", "#eadebf", "#f6eedc", "#ffffff", "#dfd0ae", "#737078",
            "#705018", "#28252c", "#39353e", "#514c58", "#5d5663", "#a32436", "#28613b",
        ],
        _ => return colors("black"),
    };
    let statuses = if LIGHT.contains(&id) {
        ["#7a5200", "#2f5b9a"]
    } else {
        ["#f0c674", "#9fc5ff"]
    };
    std::array::from_fn(|index| {
        let value = if index < values.len() {
            values[index]
        } else {
            statuses[index - values.len()]
        };
        match parse_color(value) {
            Ok(color) => color,
            Err(error) => {
                tracing::error!(%error, value, "invalid built-in theme color");
                Rgba(0, 0, 0, 255)
            }
        }
    })
}
