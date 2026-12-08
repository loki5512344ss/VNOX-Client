use slint::ComponentHandle;

use crate::ui::appearance::{BUILTIN_THEME_IDS, ThemeSpec};
use crate::ui::slint::{MainWindow, SettingsState};

use super::AppearanceHost;

/// Primary choices persist immediately; secondary presets seed an unsaved custom preview.
pub(super) fn select(
    window: &MainWindow,
    host: &dyn AppearanceHost,
    mode: &str,
    persist: bool,
) -> Result<(), String> {
    let settings = window.global::<SettingsState>();
    if matches!(mode, "light" | "dark" | "black") {
        let mut prefs = host.appearance();
        prefs.mode = mode.into();
        return super::commit(window, host, prefs, persist);
    }
    if mode != "custom" {
        if !BUILTIN_THEME_IDS.contains(&mode) {
            return Err(crate::ui::i18n::text("Unknown theme."));
        }
        let mut spec = ThemeSpec::builtin(mode);
        spec.font_size = settings.get_text_size();
        let css = spec.to_css();
        settings.set_theme_css(css.as_str().into());
        super::preview(window, &css)?;
    }
    settings.set_theme_mode("custom".into());
    settings.set_theme_error("".into());
    settings.set_theme_status(
        crate::ui::i18n::text("Edit the CSS, then preview or apply your theme.").into(),
    );
    Ok(())
}
