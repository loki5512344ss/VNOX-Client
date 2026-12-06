use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;

use slint::ComponentHandle;

use crate::AppState;
use crate::ui::appearance::{AppearancePreferences, default_theme_path, parse_css};
use crate::ui::slint::MainWindow;

mod palette;
pub use palette::{apply_main, apply_unlock};
pub fn restore(window: &MainWindow, prefs: &AppearancePreferences) {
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
    window
        .global::<crate::ui::slint::SettingsState>()
        .set_theme_css(prefs.custom_css.as_str().into());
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
                    if mode == "custom" {
                        window
                            .global::<crate::ui::slint::SettingsState>()
                            .set_theme_mode("custom".into());
                        window
                            .global::<crate::ui::slint::SettingsState>()
                            .set_theme_error("".into());
                        window
                            .global::<crate::ui::slint::SettingsState>()
                            .set_theme_status(
                                crate::ui::i18n::text(
                                    "Edit the CSS, then preview or apply your theme.",
                                )
                                .into(),
                            );
                    } else {
                        let mut prefs = state.borrow().ui.appearance.clone();
                        prefs.mode = mode.to_string();
                        report(&window, commit(&window, &state, prefs, persist));
                    }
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
                    if !size.is_finite() || !(12.0..=22.0).contains(&size) {
                        report(
                            &window,
                            Err(crate::ui::i18n::text(
                                "Text size must be between 12px and 22px.",
                            )),
                        );
                        return;
                    }
                    if window
                        .global::<crate::ui::slint::SettingsState>()
                        .get_theme_mode()
                        == "custom"
                    {
                        match parse_css(
                            window
                                .global::<crate::ui::slint::SettingsState>()
                                .get_theme_css()
                                .as_str(),
                        ) {
                            Ok(mut spec) => {
                                spec.font_size = size;
                                let css = spec.to_css();
                                window
                                    .global::<crate::ui::slint::SettingsState>()
                                    .set_theme_css(css.as_str().into());
                                report(&window, preview(&window, &css));
                            }
                            Err(error) => report(&window, Err(error)),
                        }
                    } else {
                        let mut prefs = state.borrow().ui.appearance.clone();
                        prefs.font_size = size;
                        report(&window, commit(&window, &state, prefs, persist));
                    }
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
                            custom_css: css.to_string(),
                            font_size: spec.font_size,
                        };
                        commit(&window, &state, prefs, persist)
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
