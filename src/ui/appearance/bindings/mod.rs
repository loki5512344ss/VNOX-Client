use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

use slint::ComponentHandle;

use crate::AppState;
use crate::ui::appearance::{
    AppearancePreferences, ThemeSpec, config_directory, default_theme_path, parse_css,
};
use crate::ui::slint::{MainWindow, SettingsState};

mod editor;
mod font;
mod palette;
mod picker;
pub use palette::{apply_main, apply_unlock, restore};

/// Storage behind appearance preferences. The app stores them in [`AppState`];
/// the preview example keeps an in-memory copy so it never writes to disk.
pub trait AppearanceHost {
    fn appearance(&self) -> AppearancePreferences;
    fn store_appearance(&self, prefs: AppearancePreferences);
    /// Directory holding `theme.json` and `themes/`; `None` disables theme files.
    fn theme_dir(&self) -> Option<PathBuf> {
        Some(config_directory())
    }
}

struct StateHost {
    state: Rc<RefCell<AppState>>,
    persist: bool,
}

impl AppearanceHost for StateHost {
    fn appearance(&self) -> AppearancePreferences {
        self.state.borrow().ui.appearance.clone()
    }

    fn store_appearance(&self, prefs: AppearancePreferences) {
        self.state.borrow_mut().ui.appearance = prefs;
    }

    fn theme_dir(&self) -> Option<PathBuf> {
        self.persist.then(config_directory)
    }
}

fn report(window: &MainWindow, result: Result<(), String>) {
    if let Err(error) = result {
        let settings = window.global::<SettingsState>();
        settings.set_theme_error(error.into());
        settings.set_theme_status("".into());
    }
}

fn commit(
    window: &MainWindow,
    host: &dyn AppearanceHost,
    mut prefs: AppearancePreferences,
    persist: bool,
) -> Result<(), String> {
    let settings = window.global::<SettingsState>();
    let resolved = prefs.resolve_in(host.theme_dir().as_deref(), settings.get_system_light())?;
    if resolved.warning.is_none() {
        prefs.snapshot_css = resolved.spec.to_css();
    }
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
    apply_main(window, &resolved.spec);
    palette::show_choice(&settings, &prefs);
    settings.set_theme_preview(false);
    settings.set_theme_error(resolved.warning.unwrap_or_default().into());
    settings.set_theme_status(
        crate::ui::i18n::text("Theme saved and applied throughout the app.").into(),
    );
    Ok(())
}

fn preview(window: &MainWindow, css: &str) -> Result<(), String> {
    let spec = parse_css(css)?;
    apply_main(window, &spec);
    let settings = window.global::<SettingsState>();
    settings.set_text_size(spec.font_size);
    settings.set_theme_preview(true);
    settings.set_theme_error("".into());
    settings.set_theme_status(
        crate::ui::i18n::text(
            "Previewing. Select Apply to save. Closing settings restores your saved theme.",
        )
        .into(),
    );
    Ok(())
}

/// Text for the CSS editor: the user's own theme, or the current palette as a
/// starting point if they have not written one yet.
fn editor_css(host: &dyn AppearanceHost, prefs: &AppearancePreferences, light: bool) -> String {
    let untouched = parse_css(&prefs.custom_css)
        .is_ok_and(|spec| spec.colors == ThemeSpec::builtin("black").colors);
    if untouched
        && prefs.mode != "custom"
        && let Ok(resolved) = prefs.resolve_in(host.theme_dir().as_deref(), light)
    {
        return resolved.spec.to_css();
    }
    prefs.custom_css.clone()
}

pub fn wire(window: &MainWindow, state: &Rc<RefCell<AppState>>, persist: bool) {
    let host = StateHost {
        state: state.clone(),
        persist,
    };
    wire_host(window, Rc::new(host), persist);
}

pub fn wire_host(window: &MainWindow, host: Rc<dyn AppearanceHost>, persist: bool) {
    let prefs = host.appearance();
    palette::restore_in(window, &prefs, host.theme_dir().as_deref());
    let settings = window.global::<SettingsState>();
    let css = editor_css(host.as_ref(), &prefs, settings.get_system_light());
    settings.set_theme_css(css.into());
    font::sync_editor(window, &prefs);
    settings.set_theme_file_path(
        default_theme_path()
            .with_extension("json")
            .to_string_lossy()
            .as_ref()
            .into(),
    );
    {
        let weak = window.as_weak();
        let host = host.clone();
        settings.on_style_selected(move |style| {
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
        settings.on_text_size_changed(move |size| {
            if let Some(window) = weak.upgrade() {
                let result = font::change(&window, host.as_ref(), size, persist);
                if result.is_err() {
                    window
                        .global::<SettingsState>()
                        .set_text_size(host.appearance().font_size);
                }
                report(&window, result);
            }
        });
    }
    editor::wire(window, &host, persist);
    picker::wire(window, host, persist);
}

#[cfg(test)]
#[path = "../../../../tests/unit/ui/appearance/bindings/font_tests.rs"]
mod font_tests;
#[cfg(test)]
#[path = "../../../../tests/unit/ui/appearance/bindings/theme_tests.rs"]
mod theme_tests;
