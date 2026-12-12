//! User themes: `themes/*.json` and `themes/*.css` in the configuration
//! directory, plus the watched `theme.json` next to them.
use std::io::Read;
use std::path::{Path, PathBuf};

use super::{MAX_CSS_BYTES, ThemeSpec, parse_css};

mod json;
mod share;
pub use share::{export, import};

/// Identifier of the watched `theme.json`.
pub const LIVE_ID: &str = "live";
/// Prefix of identifiers that name a file in the themes directory.
pub const FILE_PREFIX: &str = "file:";
const LIVE_FILE: &str = "theme.json";

pub fn themes_dir(config: &Path) -> PathBuf {
    config.join("themes")
}

pub fn live_path(config: &Path) -> PathBuf {
    config.join(LIVE_FILE)
}

fn extension(file: &str) -> Option<String> {
    let extension = Path::new(file).extension()?.to_str()?.to_ascii_lowercase();
    matches!(extension.as_str(), "json" | "css").then_some(extension)
}

/// Whether a persisted identifier points at a theme file. Names with path
/// separators are rejected, so a reference cannot leave the themes directory.
pub fn is_reference(id: &str) -> bool {
    id == LIVE_ID
        || id.strip_prefix(FILE_PREFIX).is_some_and(|file| {
            !file.starts_with('.') && !file.contains(['/', '\\']) && extension(file).is_some()
        })
}

/// Parses theme text; the format follows the extension of `file`.
/// Returns the display name and the palette.
pub fn parse_theme(file: &str, text: &str) -> Result<(String, ThemeSpec), String> {
    if text.len() > MAX_CSS_BYTES {
        return Err(crate::ui::i18n::text(
            "Theme file is too large: maximum 16 KB.",
        ));
    }
    let stem = Path::new(file)
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or(file);
    match extension(file).as_deref() {
        Some("json") => json::parse(text, stem),
        Some("css") => parse_css(text).map(|spec| (stem.to_owned(), spec)),
        _ => Err(wrong_extension()),
    }
}

fn wrong_extension() -> String {
    crate::ui::i18n::text("Enter a file path ending in .json or .css.")
}

/// Reads at most one byte more than the size limit, from regular files only.
fn read_limited(path: &Path) -> Result<String, String> {
    let failed = |error: std::io::Error| {
        crate::ui::i18n::format(
            "Could not open theme: {error}",
            &[("error", error.to_string())],
        )
    };
    if !std::fs::metadata(path).map_err(failed)?.is_file() {
        return Err(crate::ui::i18n::text("The theme is not a regular file."));
    }
    let mut text = String::new();
    std::fs::File::open(path)
        .map_err(failed)?
        .take(MAX_CSS_BYTES as u64 + 1)
        .read_to_string(&mut text)
        .map_err(failed)?;
    Ok(text)
}

fn file_name(path: &Path) -> Result<&str, String> {
    path.file_name()
        .and_then(|name| name.to_str())
        .filter(|name| extension(name).is_some())
        .ok_or_else(wrong_extension)
}

pub fn read_theme(path: &Path) -> Result<(String, ThemeSpec), String> {
    let name = file_name(path)?;
    parse_theme(name, &read_limited(path)?)
}

/// Loads the theme behind a file identifier; errors name the file.
pub fn load(config: Option<&Path>, id: &str) -> Result<(String, ThemeSpec), String> {
    let file = id.strip_prefix(FILE_PREFIX).unwrap_or(LIVE_FILE);
    let result = match config {
        Some(config) if id == LIVE_ID => read_theme(&live_path(config)),
        Some(config) if is_reference(id) => read_theme(&themes_dir(config).join(file)),
        _ => Err(crate::ui::i18n::text("Unknown theme.")),
    };
    result.map_err(|error| describe(file, &error))
}

pub fn describe(file: &str, error: &str) -> String {
    crate::ui::i18n::format(
        "Could not load theme {file}: {error}",
        &[("file", file.to_owned()), ("error", error.to_owned())],
    )
}

/// One file of the themes directory, valid or not.
pub struct UserTheme {
    pub file: String,
    pub theme: Result<(String, ThemeSpec), String>,
}

/// Theme files sorted by name. A missing directory has no themes.
pub fn scan(config: &Path) -> Vec<UserTheme> {
    let Ok(entries) = std::fs::read_dir(themes_dir(config)) else {
        return Vec::new();
    };
    let mut themes: Vec<_> = entries
        .filter_map(Result::ok)
        .filter(|entry| entry.path().is_file())
        .filter_map(|entry| entry.file_name().into_string().ok())
        .filter(|file| is_reference(&format!("{FILE_PREFIX}{file}")))
        .map(|file| UserTheme {
            theme: read_theme(&themes_dir(config).join(&file)),
            file,
        })
        .collect();
    themes.sort_by(|a, b| a.file.cmp(&b.file));
    themes
}

/// Contents of every theme file, compared to notice changes. Contents rather
/// than modification times, because generators may link to files with fixed times.
#[derive(Clone, Default, PartialEq)]
pub struct Contents(Vec<(String, Option<String>)>);

pub fn contents(config: &Path) -> Contents {
    let mut files: Vec<_> = scan_paths(config)
        .map(|(name, path)| (name, read_limited(&path).ok()))
        .collect();
    files.sort();
    Contents(files)
}

fn scan_paths(config: &Path) -> impl Iterator<Item = (String, PathBuf)> {
    let live = live_path(config);
    std::fs::read_dir(themes_dir(config))
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .filter_map(|entry| {
            let name = entry.file_name().into_string().ok()?;
            extension(&name)?;
            Some((name, entry.path()))
        })
        .chain(live.exists().then(|| (String::new(), live)))
}

#[cfg(test)]
#[path = "../../../../tests/unit/ui/appearance/files/tests.rs"]
mod tests;
