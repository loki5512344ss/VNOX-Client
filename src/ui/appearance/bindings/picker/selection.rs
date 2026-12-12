use slint::ComponentHandle;

use crate::ui::appearance::{BUILTIN_THEME_IDS, ThemeSpec, files};
use crate::ui::slint::{MainWindow, SettingsState};

use super::super::editor_css;
use super::{AppearanceHost, commit};

fn palette(host: &dyn AppearanceHost, id: &str) -> Result<ThemeSpec, String> {
    if files::is_reference(id) {
        files::load(host.theme_dir().as_deref(), id).map(|(_, spec)| spec)
    } else if BUILTIN_THEME_IDS.contains(&id) {
        Ok(ThemeSpec::builtin(id))
    } else {
        Err(crate::ui::i18n::text("Unknown theme."))
    }
}

/// Applies a card at once. In system mode it fills the dark or light slot,
/// whichever matches the theme. The `custom` card only opens the editor.
pub(in super::super) fn select(
    window: &MainWindow,
    host: &dyn AppearanceHost,
    id: &str,
    persist: bool,
) -> Result<(), String> {
    let settings = window.global::<SettingsState>();
    let mut prefs = host.appearance();
    if id == "custom" {
        if settings.get_theme_mode() != "custom" {
            let css = editor_css(host, &prefs, settings.get_system_light());
            settings.set_theme_css(css.into());
        }
        settings.set_theme_mode("custom".into());
        settings.set_theme_error("".into());
        settings.set_theme_status(
            crate::ui::i18n::text("Edit the CSS, then preview or apply your theme.").into(),
        );
        return Ok(());
    }
    let light = palette(host, id)?.is_light();
    // The watched file changes brightness on its own, so it cannot be half of a pair.
    let paired = prefs.follow_system && id != files::LIVE_ID;
    if !paired {
        prefs.follow_system = false;
        prefs.mode = id.into();
    } else if light {
        prefs.light_theme = id.into();
    } else {
        prefs.dark_theme = id.into();
    }
    commit(window, host, prefs, persist)?;
    if paired {
        let status = if light {
            crate::ui::i18n::text("Saved as the light theme for system mode.")
        } else {
            crate::ui::i18n::text("Saved as the dark theme for system mode.")
        };
        settings.set_theme_status(status.into());
    }
    Ok(())
}

pub(super) fn follow_system(
    window: &MainWindow,
    host: &dyn AppearanceHost,
    follow: bool,
    persist: bool,
) -> Result<(), String> {
    let system_light = window.global::<SettingsState>().get_system_light();
    let mut prefs = host.appearance();
    if follow == prefs.follow_system {
        return Ok(());
    }
    if follow {
        // The theme in use stays as its half of the pair.
        let current = prefs.mode.clone();
        if current != files::LIVE_ID
            && let Ok(spec) = palette(host, &current)
        {
            if spec.is_light() {
                prefs.light_theme = current;
            } else {
                prefs.dark_theme = current;
            }
        }
    } else {
        prefs.mode = prefs.active_theme(system_light).to_owned();
    }
    prefs.follow_system = follow;
    commit(window, host, prefs, persist)
}
