use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;

use slint::ComponentHandle;

use super::{AppearancePreferences, Rgba, ThemeSpec, default_theme_path, parse_css};
use crate::AppState;
use crate::ui::slint::{MainWindow, Theme, UnlockWindow};

fn mix(a: Rgba, b: Rgba) -> Rgba {
    Rgba(
        ((u16::from(a.0) * 7 + u16::from(b.0)) / 8) as u8,
        ((u16::from(a.1) * 7 + u16::from(b.1)) / 8) as u8,
        ((u16::from(a.2) * 7 + u16::from(b.2)) / 8) as u8,
        255,
    )
}

macro_rules! apply_palette {
    ($global:expr, $spec:expr) => {{
        let theme = $global;
        let spec = $spec;
        let c = spec.colors;
        theme.set_bg_base(c[0].color());
        theme.set_bg_surface(c[1].color());
        theme.set_bg_rail(c[2].color());
        theme.set_bg_hover(c[3].color());
        theme.set_bg_elevated(c[4].color());
        theme.set_bg_interactive(c[5].color());
        theme.set_selected(c[6].color());
        theme.set_border(c[7].color());
        theme.set_accent(c[8].color());
        theme.set_text_primary(c[9].color());
        theme.set_text_secondary(c[10].color());
        theme.set_text_muted(c[11].color());
        theme.set_text_disabled(c[12].color());
        theme.set_danger(c[13].color());
        theme.set_success(c[14].color());
        theme.set_font_size(spec.font_size);
        theme.set_avatar_bg(mix(c[4], c[8]).color());
        theme.set_voice_bg(mix(c[1], c[14]).color());
        theme.set_overlay(Rgba(0, 0, 0, if spec.is_light() { 80 } else { 145 }).color());
        theme.set_on_accent(
            if spec.is_light() {
                Rgba(255, 255, 255, 255)
            } else {
                Rgba(35, 30, 25, 255)
            }
            .color(),
        );
    }};
}

pub fn apply_main(window: &MainWindow, spec: &ThemeSpec) {
    apply_palette!(window.global::<Theme>(), spec);
}
pub fn apply_unlock(window: &UnlockWindow, spec: &ThemeSpec) {
    apply_palette!(window.global::<Theme>(), spec);
}

pub fn restore(window: &MainWindow, prefs: &AppearancePreferences) {
    if let Ok(spec) = prefs.resolve() {
        apply_main(window, &spec);
    }
    window.set_theme_mode(prefs.mode.as_str().into());
    window.set_text_size(prefs.font_size);
    window.set_theme_preview(false);
    window.set_theme_error("".into());
    window.set_theme_status("".into());
}

fn report(window: &MainWindow, result: Result<(), String>) {
    if let Err(error) = result {
        window.set_theme_error(error.into());
        window.set_theme_status("".into());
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
    window.set_theme_mode(prefs.mode.as_str().into());
    window.set_text_size(spec.font_size);
    window.set_theme_preview(false);
    window.set_theme_error("".into());
    window.set_theme_status(
        crate::ui::i18n::text("Theme saved and applied throughout the app.").into(),
    );
    Ok(())
}

fn preview(window: &MainWindow, css: &str) -> Result<(), String> {
    let spec = parse_css(css)?;
    apply_main(window, &spec);
    window.set_text_size(spec.font_size);
    window.set_theme_preview(true);
    window.set_theme_error("".into());
    window.set_theme_status(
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
    window.set_theme_css(prefs.custom_css.as_str().into());
    window.set_theme_file_path(default_theme_path().to_string_lossy().as_ref().into());
    {
        let weak = window.as_weak();
        let state = state.clone();
        window.on_theme_selected(move |mode| {
            if let Some(window) = weak.upgrade() {
                if mode == "custom" {
                    window.set_theme_mode("custom".into());
                    window.set_theme_error("".into());
                    window.set_theme_status(
                        crate::ui::i18n::text("Edit the CSS, then preview or apply your theme.")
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
        window.on_text_size_changed(move |size| {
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
                if window.get_theme_mode() == "custom" {
                    match parse_css(window.get_theme_css().as_str()) {
                        Ok(mut spec) => {
                            spec.font_size = size;
                            let css = spec.to_css();
                            window.set_theme_css(css.as_str().into());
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
        window.on_preview_theme(move |css| {
            if let Some(window) = weak.upgrade() {
                report(&window, preview(&window, css.as_str()));
            }
        });
    }
    {
        let weak = window.as_weak();
        let state = state.clone();
        window.on_apply_theme(move |css| {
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
        window.on_reset_theme(move || {
            if let Some(window) = weak.upgrade() {
                let prefs = AppearancePreferences::default();
                let css = prefs.custom_css.clone();
                let result = commit(&window, &state, prefs, persist);
                if result.is_ok() {
                    window.set_theme_css(css.into());
                }
                report(&window, result);
            }
        });
    }
    {
        let weak = window.as_weak();
        window.on_import_theme(move |path| {
            if let Some(window) = weak.upgrade() {
                let result = super::storage::import_css(Path::new(path.as_str())).and_then(|css| {
                    window.set_theme_css(css.as_str().into());
                    window.set_theme_mode("custom".into());
                    preview(&window, &css)
                });
                report(&window, result);
            }
        });
    }
    {
        let weak = window.as_weak();
        let state = state.clone();
        window.on_export_theme(move |path| {
            if let Some(window) = weak.upgrade() {
                let result = if window.get_theme_mode() == "custom" {
                    parse_css(window.get_theme_css().as_str())
                } else {
                    state.borrow().ui.appearance.resolve()
                }
                .and_then(|spec| super::storage::export_css(Path::new(path.as_str()), &spec));
                if result.is_ok() {
                    window.set_theme_error("".into());
                    window.set_theme_status(
                        crate::ui::i18n::text("CSS exported to the specified local file.").into(),
                    );
                }
                report(&window, result);
            }
        });
    }
}
