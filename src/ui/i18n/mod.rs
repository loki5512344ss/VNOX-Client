//! App-owned messages and bundled Slint translations. User content is never translated.
use std::collections::BTreeMap;
use std::sync::{
    OnceLock,
    atomic::{AtomicU8, Ordering},
};

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Language {
    English,
    Russian,
}
static LANGUAGE: AtomicU8 = AtomicU8::new(0);

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct Preferences {
    pub language: String,
}
impl Preferences {
    pub fn load() -> Self {
        preference_path()
            .and_then(|p| std::fs::read(p).ok())
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default()
    }
    pub fn choice(&self) -> &str {
        match self.language.as_str() {
            "ru" => "ru",
            "en" => "en",
            _ => "system",
        }
    }
    pub fn resolve(&self) -> Language {
        match self.choice() {
            "ru" => Language::Russian,
            "en" => Language::English,
            _ => system_language(),
        }
    }
    pub fn save(&self) -> std::io::Result<()> {
        let Some(path) = preference_path() else {
            return Ok(());
        };
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let temporary = path.with_extension("tmp");
        std::fs::write(&temporary, serde_json::to_vec(self)?)?;
        std::fs::rename(temporary, path)
    }
}
fn preference_path() -> Option<std::path::PathBuf> {
    dirs::config_dir().map(|p| p.join("vnox/language.json"))
}
fn language_from_locale(value: &str) -> Language {
    let language = value.split(['_', '-', '.', ':']).next().unwrap_or_default();
    if language.eq_ignore_ascii_case("ru") {
        Language::Russian
    } else {
        Language::English
    }
}
fn system_language() -> Language {
    sys_locale::get_locale()
        .map(|value| language_from_locale(&value))
        .unwrap_or(Language::English)
}
pub fn initialize() {
    set_language(Preferences::load().resolve());
}
pub fn current() -> Language {
    if LANGUAGE.load(Ordering::Relaxed) == 1 {
        Language::Russian
    } else {
        Language::English
    }
}
pub fn set_language(language: Language) {
    LANGUAGE.store(u8::from(language == Language::Russian), Ordering::Relaxed);
    // Components may not have registered their catalogs before the first window is created.
    let _ = slint::select_bundled_translation(if language == Language::Russian {
        "ru"
    } else {
        "en"
    });
}
fn catalog() -> &'static BTreeMap<String, serde_json::Value> {
    static CATALOG: OnceLock<BTreeMap<String, serde_json::Value>> = OnceLock::new();
    CATALOG.get_or_init(|| {
        serde_json::from_str(include_str!("../../../translations/ru.json"))
            .expect("validated bundled translation catalog")
    })
}
pub fn text_in(language: Language, source: &str) -> String {
    if language == Language::Russian {
        catalog()
            .get(source)
            .and_then(|v| v.as_str())
            .unwrap_or(source)
            .into()
    } else {
        source.into()
    }
}
pub fn text(source: &str) -> String {
    text_in(current(), source)
}
/// Substitute only placeholders in an app-owned template, never recurse into arguments.
pub fn format_in(language: Language, source: &str, args: &[(&str, String)]) -> String {
    let template = text_in(language, source);
    let mut out = String::with_capacity(template.len());
    let mut rest = template.as_str();
    while let Some(start) = rest.find('{') {
        out.push_str(&rest[..start]);
        let tail = &rest[start..];
        if let Some(end) = tail.find('}') {
            let key = &tail[1..end];
            if let Some((_, value)) = args.iter().find(|(name, _)| *name == key) {
                out.push_str(value);
            } else {
                out.push_str(&tail[..=end]);
            }
            rest = &tail[end + 1..];
        } else {
            out.push_str(tail);
            rest = "";
            break;
        }
    }
    out.push_str(rest);
    out
}
pub fn format(source: &str, args: &[(&str, String)]) -> String {
    format_in(current(), source, args)
}

/// A semantic app message retains its key and parameters across language changes.
#[derive(Clone, Debug)]
pub enum Message {
    App(&'static str, Vec<(&'static str, String)>),
    Raw(String),
    /// Text sent by a server: translated when the catalogue knows it, shown as received otherwise.
    Server(String),
}
impl Message {
    pub fn with(source: &'static str, args: Vec<(&'static str, String)>) -> Self {
        Self::App(source, args)
    }
}
impl From<&'static str> for Message {
    fn from(source: &'static str) -> Self {
        Self::App(source, Vec::new())
    }
}
impl From<String> for Message {
    fn from(value: String) -> Self {
        Self::Raw(value)
    }
}
impl std::fmt::Display for Message {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::App(source, args) => f.write_str(&format(source, args)),
            Self::Raw(value) => f.write_str(value),
            Self::Server(value) => f.write_str(&text(value)),
        }
    }
}
pub fn wire(window: &super::slint::MainWindow, persist: bool) {
    use slint::ComponentHandle;
    window.set_language_choice(Preferences::load().choice().into());
    set_language(current());
    let weak = window.as_weak();
    window.on_language_selected(move |choice| {
        let prefs = Preferences {
            language: choice.to_string(),
        };
        if !matches!(choice.as_str(), "system" | "ru" | "en") {
            return;
        }
        if persist && let Err(error) = prefs.save() {
            tracing::warn!(%error, "could not save language preference");
            if let Some(window) = weak.upgrade() {
                window.set_theme_error(
                    format(
                        "Could not save language preference: {error}",
                        &[("error", error.to_string())],
                    )
                    .into(),
                );
            }
            return;
        }
        set_language(prefs.resolve());
        if let Some(window) = weak.upgrade() {
            window.set_language_choice(prefs.choice().into());
            // Transient validation messages belong to the previous edit. Drafts and inputs stay intact.
            window.set_theme_error("".into());
            window.set_theme_status("".into());
            window.set_avatar_error("".into());
            super::chat_media::refresh_language(&window);
        }
    });
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn locale_resolution_and_invalid_preferences_fall_back() {
        assert_eq!(language_from_locale("ru_RU.UTF-8"), Language::Russian);
        assert_eq!(language_from_locale("ru-UA"), Language::Russian);
        assert_eq!(language_from_locale("pl_PL.UTF-8"), Language::English);
        assert_eq!(
            Preferences {
                language: "uk".into()
            }
            .choice(),
            "system"
        );
        assert_eq!(
            serde_json::from_str::<Preferences>("{}").unwrap().choice(),
            "system"
        );
    }
    #[test]
    fn interpolation_does_not_translate_or_reprocess_untrusted_values() {
        assert_eq!(
            format_in(
                Language::Russian,
                "Connection lost: {reason}",
                &[("reason", "{reason} Reply online".into())]
            ),
            "Соединение потеряно: {reason} Reply online"
        );
        assert_eq!(text_in(Language::English, "Settings"), "Settings");
        assert_eq!(text_in(Language::Russian, "Settings"), "Настройки");
    }
}
