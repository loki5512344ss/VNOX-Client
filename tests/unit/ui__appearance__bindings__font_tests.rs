//! Include from appearance/bindings/mod.rs as a cfg(test) child module.
//! Exercises existing wire/restore and generated callbacks; no new helper API.
use super::*;
use crate::ui::appearance::{Rgba, ThemeSpec};
use crate::ui::slint::{SettingsState, Theme};
use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType};
use slint::platform::{Platform, PlatformError, WindowAdapter};

struct Headless;
impl Platform for Headless {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, PlatformError> {
        Ok(MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer))
    }
}

fn fixture(check: impl FnOnce(MainWindow, Rc<RefCell<AppState>>) + Send + 'static) {
    std::thread::spawn(move || {
        slint::platform::set_platform(Box::new(Headless)).unwrap();
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let _guard = runtime.enter();
        let identity = crate::identity::generate("font fixture");
        let net = crate::net::spawn(identity.clone());
        let state = Rc::new(RefCell::new(AppState {
            audio_shutdown: None,
            microphone_test: None,
            device_refresh: Default::default(),
            webhooks: None,
            connection_generation: 0,
            identity,
            net,
            ui: Default::default(),
            audio: None,
            voice_channel: None,
            last_pipeline_config: None,
        }));
        let window = MainWindow::new().unwrap();
        wire(&window, &state, false); // No writes to the user's profile.
        check(window, state);
    })
    .join()
    .unwrap();
}

fn assert_sizes(window: &MainWindow, state: &Rc<RefCell<AppState>>, size: f32) {
    let prefs = state.borrow().ui.appearance.clone();
    let reloaded: AppearancePreferences =
        serde_json::from_str(&serde_json::to_string(&prefs).unwrap()).unwrap();
    assert_eq!(reloaded.font_size, size);
    assert_eq!(reloaded.resolve().unwrap().font_size, size);
    assert_eq!(parse_css(&reloaded.custom_css).unwrap().font_size, size);
    assert_eq!(window.global::<Theme>().get_font_size(), size);
    assert_eq!(window.global::<SettingsState>().get_text_size(), size);
    assert_eq!(
        parse_css(window.global::<SettingsState>().get_theme_css().as_str())
            .unwrap()
            .font_size,
        size
    );
}

#[test]
fn custom_slider_commits_size_preserving_saved_and_unapplied_palettes() {
    fixture(|window, state| {
        let settings = window.global::<SettingsState>();
        settings.invoke_apply_theme(ThemeSpec::builtin("dark").to_css().into());
        let saved_colors = state.borrow().ui.appearance.resolve().unwrap().colors;
        let mut draft = ThemeSpec::builtin("light");
        draft.colors[0] = Rgba(18, 52, 86, 255);
        settings.set_theme_css(draft.to_css().into());
        settings.invoke_text_size_changed(20.0);
        assert_sizes(&window, &state, 20.0);
        assert_eq!(
            state.borrow().ui.appearance.resolve().unwrap().colors,
            saved_colors
        );
        assert_eq!(
            parse_css(settings.get_theme_css().as_str()).unwrap().colors,
            draft.colors
        );
        restore(&window, &state.borrow().ui.appearance);
        assert_sizes(&window, &state, 20.0);
    });
}

#[test]
fn builtin_slider_then_custom_apply_does_not_revert_font() {
    fixture(|window, state| {
        let settings = window.global::<SettingsState>();
        settings.invoke_text_size_changed(20.0);
        settings.invoke_theme_selected("custom".into());
        settings.invoke_apply_theme(settings.get_theme_css());
        assert_sizes(&window, &state, 20.0);
    });
}

#[test]
fn css_apply_commits_size_and_cancel_preview_restores_editor_size() {
    fixture(|window, state| {
        let settings = window.global::<SettingsState>();
        let mut applied = ThemeSpec::builtin("dark");
        applied.font_size = 18.0;
        settings.invoke_apply_theme(applied.to_css().into());
        assert_sizes(&window, &state, 18.0);
        let mut draft = ThemeSpec::builtin("light");
        draft.font_size = 22.0;
        settings.set_theme_css(draft.to_css().into());
        settings.invoke_preview_theme(settings.get_theme_css());
        assert_eq!(window.global::<Theme>().get_font_size(), 22.0);
        assert_eq!(state.borrow().ui.appearance.font_size, 18.0);
        restore(&window, &state.borrow().ui.appearance);
        assert_sizes(&window, &state, 18.0);
    });
}

#[test]
fn invalid_draft_and_invalid_size_reject_without_partial_changes() {
    fixture(|window, state| {
        let settings = window.global::<SettingsState>();
        // Test both modes: built-in slider must also preserve an invalid editor draft.
        for mode in ["black", "custom"] {
            settings.invoke_theme_selected(mode.into());
            settings.set_theme_css("body { invalid draft }".into());
            let before = serde_json::to_string(&state.borrow().ui.appearance).unwrap();
            let live = window.global::<Theme>().get_font_size();
            for size in [20.0, f32::NAN, f32::INFINITY, 11.0, 23.0] {
                settings.invoke_text_size_changed(size);
                assert_eq!(
                    serde_json::to_string(&state.borrow().ui.appearance).unwrap(),
                    before
                );
                assert_eq!(settings.get_theme_css(), "body { invalid draft }");
                assert_eq!(window.global::<Theme>().get_font_size(), live);
                assert!(!settings.get_theme_error().is_empty());
            }
        }
    });
}

#[test]
fn invalid_css_slider_preupdate_rolls_back_displayed_size_to_committed_value() {
    fixture(|window, state| {
        let settings = window.global::<SettingsState>();
        for mode in ["black", "custom"] {
            settings.invoke_theme_selected(mode.into());
            let before = serde_json::to_string(&state.borrow().ui.appearance).unwrap();
            let committed = state.borrow().ui.appearance.font_size;
            let live = window.global::<Theme>().get_font_size();
            assert_eq!(settings.get_text_size(), committed);
            assert_ne!(committed, 20.0);
            settings.set_theme_css("body { invalid slider draft }".into());
            // The real slider updates its two-way bound value before invoking
            // text-size-changed. Calling only the callback misses this mutation.
            settings.set_text_size(20.0);
            settings.invoke_text_size_changed(20.0);
            assert_eq!(
                serde_json::to_string(&state.borrow().ui.appearance).unwrap(),
                before
            );
            assert_eq!(window.global::<Theme>().get_font_size(), live);
            assert_eq!(settings.get_theme_css(), "body { invalid slider draft }");
            assert!(!settings.get_theme_error().is_empty());
            assert_eq!(
                settings.get_text_size(),
                committed,
                "rejected slider must roll back its preupdated value"
            );
        }
    });
}

#[test]
fn invalid_sizes_with_valid_css_preserve_preferences_editor_and_live_size() {
    fixture(|window, state| {
        let settings = window.global::<SettingsState>();
        for mode in ["black", "custom"] {
            settings.invoke_theme_selected(mode.into());
            let before = serde_json::to_string(&state.borrow().ui.appearance).unwrap();
            let css = settings.get_theme_css();
            assert!(parse_css(css.as_str()).is_ok());
            let live = window.global::<Theme>().get_font_size();
            let slider = settings.get_text_size();
            for size in [f32::NAN, f32::INFINITY, 11.0, 23.0] {
                settings.invoke_text_size_changed(size);
                assert_eq!(
                    serde_json::to_string(&state.borrow().ui.appearance).unwrap(),
                    before
                );
                assert_eq!(settings.get_theme_css(), css);
                assert_eq!(window.global::<Theme>().get_font_size(), live);
                assert_eq!(settings.get_text_size(), slider);
                assert!(!settings.get_theme_error().is_empty());
            }
        }
    });
}
