//! CSS editor and theme file sharing.
use std::path::Path;
use std::rc::Rc;

use slint::ComponentHandle;

use crate::ui::appearance::{AppearancePreferences, files, parse_css};
use crate::ui::slint::{MainWindow, SettingsState};

use super::{AppearanceHost, commit, picker, preview, report};

fn apply(
    window: &MainWindow,
    host: &dyn AppearanceHost,
    css: &str,
    persist: bool,
) -> Result<(), String> {
    let spec = parse_css(css)?;
    let canonical = spec.to_css();
    let prefs = AppearancePreferences {
        mode: "custom".into(),
        custom_css: canonical.clone(),
        font_size: spec.font_size,
        follow_system: false,
        ..host.appearance()
    };
    commit(window, host, prefs, persist)?;
    window
        .global::<SettingsState>()
        .set_theme_css(canonical.into());
    picker::show_cards(window, host);
    Ok(())
}

fn reset(window: &MainWindow, host: &dyn AppearanceHost, persist: bool) -> Result<(), String> {
    let prefs = AppearancePreferences::default();
    let css = prefs.custom_css.clone();
    commit(window, host, prefs, persist)?;
    window.global::<SettingsState>().set_theme_css(css.into());
    picker::show_cards(window, host);
    Ok(())
}

fn import(
    window: &MainWindow,
    host: &dyn AppearanceHost,
    path: &str,
    persist: bool,
) -> Result<(), String> {
    let directory = host
        .theme_dir()
        .ok_or_else(|| crate::ui::i18n::text("Theme files are not available here."))?;
    let file = files::import(Path::new(path.trim()), &directory)?;
    picker::show_cards(window, host);
    picker::select(
        window,
        host,
        &format!("{}{file}", files::FILE_PREFIX),
        persist,
    )
}

/// Exports the editor draft while editing, otherwise the theme on screen.
fn export(window: &MainWindow, host: &dyn AppearanceHost, path: &str) -> Result<(), String> {
    let settings = window.global::<SettingsState>();
    let spec = if settings.get_theme_mode() == "custom" {
        parse_css(settings.get_theme_css().as_str())?
    } else {
        host.appearance()
            .resolve_in(host.theme_dir().as_deref(), settings.get_system_light())?
            .spec
    };
    files::export(Path::new(path.trim()), &spec)?;
    settings.set_theme_error("".into());
    settings.set_theme_status(crate::ui::i18n::text("Theme exported to the file.").into());
    Ok(())
}

pub(super) fn wire(window: &MainWindow, host: &Rc<dyn AppearanceHost>, persist: bool) {
    let settings = window.global::<SettingsState>();
    {
        let weak = window.as_weak();
        settings.on_preview_theme(move |css| {
            if let Some(window) = weak.upgrade() {
                report(&window, preview(&window, css.as_str()));
            }
        });
    }
    {
        let weak = window.as_weak();
        let host = host.clone();
        settings.on_apply_theme(move |css| {
            if let Some(window) = weak.upgrade() {
                report(
                    &window,
                    apply(&window, host.as_ref(), css.as_str(), persist),
                );
            }
        });
    }
    {
        let weak = window.as_weak();
        let host = host.clone();
        settings.on_reset_theme(move || {
            if let Some(window) = weak.upgrade() {
                report(&window, reset(&window, host.as_ref(), persist));
            }
        });
    }
    {
        let weak = window.as_weak();
        let host = host.clone();
        settings.on_import_theme(move |path| {
            if let Some(window) = weak.upgrade() {
                report(
                    &window,
                    import(&window, host.as_ref(), path.as_str(), persist),
                );
            }
        });
    }
    {
        let weak = window.as_weak();
        let host = host.clone();
        settings.on_export_theme(move |path| {
            if let Some(window) = weak.upgrade() {
                report(&window, export(&window, host.as_ref(), path.as_str()));
            }
        });
    }
}
