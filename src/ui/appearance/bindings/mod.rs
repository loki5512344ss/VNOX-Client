use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;

use slint::ComponentHandle;

use crate::AppState;
use crate::ui::appearance::{AppearancePreferences, default_theme_path, parse_css};
use crate::ui::slint::MainWindow;

mod font;
mod palette;
mod selection;
pub use palette::{apply_main, apply_unlock};
pub fn restore(window: &MainWindow, prefs: &AppearancePreferences) {
    font::sync_editor(window, prefs);
    if let Ok(spec) = prefs.resolve() {
        apply_main(window, &spec);
    }
    window
        .global::<crate::ui::slint::SettingsState>()
        .set_theme_mode(prefs.mode.as_str().into());
    window
        .global::<crate::ui::slint::SettingsState>()
        .set_text_size(prefs.font_size);
    window
        .global::<crate::ui::slint::SettingsState>()
        .set_theme_preview(false);
    window
        .global::<crate::ui::slint::SettingsState>()
        .set_theme_error("".into());
    window
        .global::<crate::ui::slint::SettingsState>()
        .set_theme_status("".into());
}

fn report(window: &MainWindow, result: Result<(), String>) {
    if let Err(error) = result {
        window
            .global::<crate::ui::slint::SettingsState>()
            .set_theme_error(error.into());
        window
            .global::<crate::ui::slint::SettingsState>()
            .set_theme_status("".into());
    }
}

fn commit(
    window: &MainWindow,
    state: &Rc<RefCell<AppState>>,
    prefs: AppearancePreferences,
    persist: bool,
) -> Result<(), String> {
    let spec = prefs.resolve()?;
    if persist {
        prefs.save().map_err(|error| {
            crate::ui::i18n::format(
                "Could not save theme preferences: {error}",
                &[("error", error.to_string())],
            )
        })?;
    }
    state.borrow_mut().ui.appearance = prefs.clone();
    font::sync_editor(window, &prefs);
    apply_main(window, &spec);
    window
        .global::<crate::ui::slint::SettingsState>()
        .set_theme_mode(prefs.mode.as_str().into());
    window
        .global::<crate::ui::slint::SettingsState>()
        .set_text_size(spec.font_size);
    window
        .global::<crate::ui::slint::SettingsState>()
        .set_theme_preview(false);
    window
        .global::<crate::ui::slint::SettingsState>()
        .set_theme_error("".into());
    window
        .global::<crate::ui::slint::SettingsState>()
        .set_theme_status(
            crate::ui::i18n::text("Theme saved and applied throughout the app.").into(),
        );
    Ok(())
}

fn preview(window: &MainWindow, css: &str) -> Result<(), String> {
    let spec = parse_css(css)?;
    apply_main(window, &spec);
    window
        .global::<crate::ui::slint::SettingsState>()
        .set_text_size(spec.font_size);
    window
        .global::<crate::ui::slint::SettingsState>()
        .set_theme_preview(true);
    window
        .global::<crate::ui::slint::SettingsState>()
        .set_theme_error("".into());
    window
        .global::<crate::ui::slint::SettingsState>()
        .set_theme_status(
            crate::ui::i18n::text(
                "Previewing. Select Apply to save. Closing settings restores your saved theme.",
            )
            .into(),
        );
    Ok(())
}

pub fn wire(window: &MainWindow, state: &Rc<RefCell<AppState>>, persist: bool) {
    let prefs = state.borrow().ui.appearance.clone();
    restore(window, &prefs);
    let editor_css = if !matches!(prefs.mode.as_str(), "light" | "dark" | "black" | "custom") {
        prefs
            .resolve()
            .map(|spec| spec.to_css())
            .unwrap_or_else(|_| prefs.custom_css.clone())
    } else {
        prefs.custom_css.clone()
    };
    window
        .global::<crate::ui::slint::SettingsState>()
        .set_theme_css(editor_css.as_str().into());
    font::sync_editor(window, &prefs);
    window
        .global::<crate::ui::slint::SettingsState>()
        .set_theme_file_path(default_theme_path().to_string_lossy().as_ref().into());
    {
        let weak = window.as_weak();
        let state = state.clone();
        window
            .global::<crate::ui::slint::SettingsState>()
            .on_theme_selected(move |mode| {
                if let Some(window) = weak.upgrade() {
                    report(
                        &window,
                        selection::select(&window, &state, mode.as_str(), persist),
                    );
                }
            });
    }
    {
        let weak = window.as_weak();
        let state = state.clone();
        window
            .global::<crate::ui::slint::SettingsState>()
            .on_text_size_changed(move |size| {
                if let Some(window) = weak.upgrade() {
                    let result = font::change(&window, &state, size, persist);
                    if result.is_err() {
                        window
                            .global::<crate::ui::slint::SettingsState>()
                            .set_text_size(state.borrow().ui.appearance.font_size);
                    }
                    report(&window, result);
                }
            });
    }
    {
        let weak = window.as_weak();
        window
            .global::<crate::ui::slint::SettingsState>()
            .on_preview_theme(move |css| {
                if let Some(window) = weak.upgrade() {
                    report(&window, preview(&window, css.as_str()));
                }
            });
    }
    {
        let weak = window.as_weak();
        let state = state.clone();
        window
            .global::<crate::ui::slint::SettingsState>()
            .on_apply_theme(move |css| {
                if let Some(window) = weak.upgrade() {
                    let result = parse_css(css.as_str()).and_then(|spec| {
                        let prefs = AppearancePreferences {
                            mode: "custom".into(),
                            custom_css: spec.to_css(),
                            font_size: spec.font_size,
                        };
                        let canonical = prefs.custom_css.clone();
                        commit(&window, &state, prefs, persist)?;
                        window
                            .global::<crate::ui::slint::SettingsState>()
                            .set_theme_css(canonical.into());
                        Ok(())
                    });
                    report(&window, result);
                }
            });
    }
    {
        let weak = window.as_weak();
        let state = state.clone();
        window
            .global::<crate::ui::slint::SettingsState>()
            .on_reset_theme(move || {
                if let Some(window) = weak.upgrade() {
                    let prefs = AppearancePreferences::default();
                    let css = prefs.custom_css.clone();
                    let result = commit(&window, &state, prefs, persist);
                    if result.is_ok() {
                        window
                            .global::<crate::ui::slint::SettingsState>()
                            .set_theme_css(css.into());
                    }
                    report(&window, result);
                }
            });
    }
    {
        let weak = window.as_weak();
        window
            .global::<crate::ui::slint::SettingsState>()
            .on_import_theme(move |path| {
                if let Some(window) = weak.upgrade() {
                    let result =
                        crate::ui::appearance::storage::import_css(Path::new(path.as_str()))
                            .and_then(|css| {
                                window
                                    .global::<crate::ui::slint::SettingsState>()
                                    .set_theme_css(css.as_str().into());
                                window
                                    .global::<crate::ui::slint::SettingsState>()
                                    .set_theme_mode("custom".into());
                                preview(&window, &css)
                            });
                    report(&window, result);
                }
            });
    }
    {
        let weak = window.as_weak();
        let state = state.clone();
        window
            .global::<crate::ui::slint::SettingsState>()
            .on_export_theme(move |path| {
                if let Some(window) = weak.upgrade() {
                    let result = if window
                        .global::<crate::ui::slint::SettingsState>()
                        .get_theme_mode()
                        == "custom"
                    {
                        parse_css(
                            window
                                .global::<crate::ui::slint::SettingsState>()
                                .get_theme_css()
                                .as_str(),
                        )
                    } else {
                        state.borrow().ui.appearance.resolve()
                    }
                    .and_then(|spec| {
                        crate::ui::appearance::storage::export_css(Path::new(path.as_str()), &spec)
                    });
                    if result.is_ok() {
                        window
                            .global::<crate::ui::slint::SettingsState>()
                            .set_theme_error("".into());
                        window
                            .global::<crate::ui::slint::SettingsState>()
                            .set_theme_status(
                                crate::ui::i18n::text("CSS exported to the specified local file.")
                                    .into(),
                            );
                    }
                    report(&window, result);
                }
            });
    }
}
#[cfg(test)]
#[path = "../../../../tests/unit/ui__appearance__bindings__font_tests.rs"]
mod font_tests;
