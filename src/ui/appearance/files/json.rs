//! JSON theme format: `{"name": "…", "colors": {"bg": "#101010", …}}`.
use serde_json::{Map, Value};

use super::super::css::parse_color;
use super::super::{COLOR_TOKENS, ThemeSpec};

const PREFIX: &str = "--vnox-";

fn invalid() -> String {
    crate::ui::i18n::text(
        "A JSON theme is an object with a \"colors\" object and an optional \"name\".",
    )
}

pub(super) fn parse(text: &str, fallback_name: &str) -> Result<(String, ThemeSpec), String> {
    let value: Value = serde_json::from_str(text).map_err(|error| {
        crate::ui::i18n::format("Invalid JSON: {error}", &[("error", error.to_string())])
    })?;
    let object = value.as_object().ok_or_else(invalid)?;
    if object.keys().any(|key| key != "name" && key != "colors") {
        return Err(invalid());
    }
    let name = match object.get("name") {
        None => fallback_name,
        Some(name) => name.as_str().ok_or_else(invalid)?,
    };
    let colors = object
        .get("colors")
        .and_then(Value::as_object)
        .filter(|colors| !colors.is_empty())
        .ok_or_else(invalid)?;
    let mut parsed = Vec::with_capacity(colors.len());
    for (key, value) in colors {
        let index = COLOR_TOKENS
            .iter()
            .position(|token| token.strip_prefix(PREFIX) == Some(key))
            .ok_or_else(|| {
                crate::ui::i18n::format("Unknown colour name: {key}", &[("key", key.clone())])
            })?;
        let color = value
            .as_str()
            .ok_or_else(|| {
                crate::ui::i18n::format("Invalid colour: {text}", &[("text", value.to_string())])
            })
            .and_then(parse_color)
            .map_err(|error| format!("{key}: {error}"))?;
        parsed.push((index, color));
    }
    // Colours left out come from the built-in theme of the same brightness.
    let mut theme = ThemeSpec::builtin("dark");
    if let Some((_, background)) = parsed.iter().find(|(index, _)| *index == 0) {
        let mut probe = theme.clone();
        probe.colors[0] = *background;
        if probe.is_light() {
            theme = ThemeSpec::builtin("light");
        }
    }
    for (index, color) in parsed {
        theme.colors[index] = color;
    }
    Ok((name.to_owned(), theme))
}

pub(super) fn serialize(theme: &ThemeSpec, name: &str) -> String {
    let colors: Map<String, Value> = COLOR_TOKENS
        .iter()
        .zip(theme.colors)
        .map(|(token, color)| {
            (
                token.trim_start_matches(PREFIX).to_owned(),
                Value::String(color.css()),
            )
        })
        .collect();
    format!(
        "{:#}\n",
        serde_json::json!({"name": name, "colors": colors})
    )
}
