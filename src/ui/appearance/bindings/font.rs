use slint::ComponentHandle;

use crate::ui::appearance::{AppearancePreferences, parse_css};
use crate::ui::slint::{MainWindow, SettingsState};

use super::AppearanceHost;

/// Keep valid draft colors while restoring the committed size.
pub(super) fn sync_editor(window: &MainWindow, prefs: &AppearancePreferences) {
    let settings = window.global::<SettingsState>();
    let css = settings.get_theme_css();
    if let Ok(mut spec) = parse_css(css.as_str()).or_else(|_| parse_css(&prefs.custom_css)) {
        spec.font_size = prefs.font_size;
        settings.set_theme_css(spec.to_css().into());
    }
}

/// Validate both CSS documents before saving only the font change.
pub(super) fn change(
    window: &MainWindow,
    host: &dyn AppearanceHost,
    size: f32,
    persist: bool,
) -> Result<(), String> {
    if !size.is_finite() || !(12.0..=22.0).contains(&size) {
        return Err(crate::ui::i18n::text(
            "Text size must be between 12px and 22px.",
        ));
    }
    let settings = window.global::<SettingsState>();
    let mut draft = parse_css(settings.get_theme_css().as_str())?;
    let mut prefs = host.appearance();
    let mut saved = parse_css(&prefs.custom_css)?;
    draft.font_size = size;
    saved.font_size = size;
    prefs.font_size = size;
    prefs.custom_css = saved.to_css();
    let custom = settings.get_theme_mode() == "custom";
    super::commit(window, host, prefs, persist)?;
    let css = draft.to_css();
    settings.set_theme_css(css.as_str().into());
    if custom {
        settings.set_theme_mode("custom".into());
        super::preview(window, &css)?;
    }
    Ok(())
}
