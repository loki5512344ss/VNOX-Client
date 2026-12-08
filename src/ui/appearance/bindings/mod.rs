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
pub use palette::{apply_main, apply_unlock, restore};

/// Storage behind appearance preferences. The app stores them in [`AppState`];
/// the preview example keeps an in-memory copy so it never writes to disk.
pub trait AppearanceHost {
    fn appearance(&self) -> AppearancePreferences;
    fn store_appearance(&self, prefs: AppearancePreferences);
}

struct StateHost(Rc<RefCell<AppState>>);

impl AppearanceHost for StateHost {
    fn appearance(&self) -> AppearancePreferences {
        self.0.borrow().ui.appearance.clone()
    }

    fn store_appearance(&self, prefs: AppearancePreferences) {
        self.0.borrow_mut().ui.appearance = prefs;
    }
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
    host: &dyn AppearanceHost,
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
    host.store_appearance(prefs.clone());
    font::sync_editor(window, &prefs);
    apply_main(window, &spec);
    window
        .global::<crate::ui::slint::SettingsState>()
        .set_theme_mode(prefs.mode.as_str().into());
    window
        .global::<crate::ui::slint::SettingsState>()
        .set_theme_style(prefs.style.as_str().into());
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
    wire_host(window, Rc::new(StateHost(state.clone())), persist);
}

pub fn wire_host(window: &MainWindow, host: Rc<dyn AppearanceHost>, persist: bool) {
    let prefs = host.appearance();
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
        let host = host.clone();
        window
            .global::<crate::ui::slint::SettingsState>()
            .on_theme_selected(move |mode| {
                if let Some(window) = weak.upgrade() {
                    report(
                        &window,
                        selection::select(&window, host.as_ref(), mode.as_str(), persist),
                    );
                }
            });
    }
    {
        let weak = window.as_weak();
        let host = host.clone();
        window
            .global::<crate::ui::slint::SettingsState>()
            .on_style_selected(move |style| {
                if let Some(window) = weak.upgrade() {
                    let mut prefs = host.appearance();
                    prefs.style = style.to_string();
                    report(&window, commit(&window, host.as_ref(), prefs, persist));
                }
            });
    }
    {
        let weak = window.as_weak();
        let host = host.clone();
        window
            .global::<crate::ui::slint::SettingsState>()
            .on_text_size_changed(move |size| {
                if let Some(window) = weak.upgrade() {
                    let result = font::change(&window, host.as_ref(), size, persist);
                    if result.is_err() {
                        window
                            .global::<crate::ui::slint::SettingsState>()
                            .set_text_size(host.appearance().font_size);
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
        let host = host.clone();
        window
            .global::<crate::ui::slint::SettingsState>()
            .on_apply_theme(move |css| {
                if let Some(window) = weak.upgrade() {
                    let result = parse_css(css.as_str()).and_then(|spec| {
                        let prefs = AppearancePreferences {
                            mode: "custom".into(),
                            custom_css: spec.to_css(),
                            font_size: spec.font_size,
                            style: host.appearance().style,
                        };
                        let canonical = prefs.custom_css.clone();
                        commit(&window, host.as_ref(), prefs, persist)?;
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
        let host = host.clone();
        window
            .global::<crate::ui::slint::SettingsState>()
            .on_reset_theme(move || {
                if let Some(window) = weak.upgrade() {
                    let prefs = AppearancePreferences::default();
                    let css = prefs.custom_css.clone();
                    let result = commit(&window, host.as_ref(), prefs, persist);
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
        let host = host.clone();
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
                        host.appearance().resolve()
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
#[path = "../../../../tests/unit/ui/appearance/bindings/font_tests.rs"]
mod font_tests;
