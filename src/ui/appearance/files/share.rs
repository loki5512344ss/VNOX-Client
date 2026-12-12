//! Sharing themes as files: export the current palette, install a received one.
use std::path::Path;

use super::super::ThemeSpec;
use super::{extension, file_name, json, parse_theme, read_limited, themes_dir, wrong_extension};

/// Writes the palette as JSON or CSS, chosen by the extension of `path`.
pub fn export(path: &Path, theme: &ThemeSpec) -> Result<(), String> {
    let name = file_name(path)?;
    let text = match extension(name).as_deref() {
        Some("json") => json::serialize(
            theme,
            path.file_stem()
                .and_then(|stem| stem.to_str())
                .unwrap_or("theme"),
        ),
        Some("css") => theme.to_css(),
        _ => return Err(wrong_extension()),
    };
    // The path is explicitly provided by the local export action. No network I/O.
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent).map_err(cannot_save)?;
    }
    std::fs::write(path, text).map_err(cannot_save)
}

fn cannot_save(error: std::io::Error) -> String {
    crate::ui::i18n::format(
        "Could not save theme file: {error}",
        &[("error", error.to_string())],
    )
}

/// Validates a theme file and copies it into the themes directory, never over a
/// different file. Returns the installed file name.
pub fn import(path: &Path, config: &Path) -> Result<String, String> {
    let name = file_name(path)?;
    let text = read_limited(path)?;
    parse_theme(name, &text)?;
    let directory = themes_dir(config);
    std::fs::create_dir_all(&directory).map_err(cannot_save)?;
    let installed = path.parent().and_then(|parent| parent.canonicalize().ok());
    if installed.is_some() && installed == directory.canonicalize().ok() && !name.starts_with('.') {
        return Ok(name.to_owned());
    }
    let stem = path
        .file_stem()
        .and_then(|stem| stem.to_str())
        .map(|stem| stem.trim_start_matches('.').replace('\\', "-"))
        .filter(|stem| !stem.is_empty())
        .unwrap_or_else(|| "theme".into());
    let extension = extension(name).ok_or_else(wrong_extension)?;
    for number in 1..1000 {
        let candidate = if number == 1 {
            format!("{stem}.{extension}")
        } else {
            format!("{stem}-{number}.{extension}")
        };
        let target = directory.join(&candidate);
        if !target.exists() {
            std::fs::write(&target, &text).map_err(cannot_save)?;
            return Ok(candidate);
        }
        if read_limited(&target).is_ok_and(|existing| existing == text) {
            return Ok(candidate);
        }
    }
    Err(crate::ui::i18n::text(
        "Too many themes with this name. Rename the file and try again.",
    ))
}
