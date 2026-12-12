use std::path::Path;

use slint::ComponentHandle;

use crate::ui::appearance::{AppearancePreferences, Rgba, ThemeSpec, config_directory};
use crate::ui::slint::{MainWindow, SettingsState, Theme, UnlockWindow};

use super::font;

/// Applies the saved appearance, discarding any unsaved preview.
pub fn restore(window: &MainWindow, prefs: &AppearancePreferences) {
    restore_in(window, prefs, Some(&config_directory()));
}

pub(super) fn restore_in(
    window: &MainWindow,
    prefs: &AppearancePreferences,
    directory: Option<&Path>,
) {
    font::sync_editor(window, prefs);
    let settings = window.global::<SettingsState>();
    let mut warning = None;
    if let Ok(resolved) = prefs.resolve_in(directory, settings.get_system_light()) {
        apply_main(window, &resolved.spec);
        warning = resolved.warning;
    }
    show_choice(&settings, prefs);
    settings.set_theme_preview(false);
    settings.set_theme_error(warning.unwrap_or_default().into());
    settings.set_theme_status("".into());
}

/// Mirrors the saved choice into the settings page.
pub(super) fn show_choice(settings: &SettingsState<'_>, prefs: &AppearancePreferences) {
    settings.set_theme_mode(prefs.active_theme(settings.get_system_light()).into());
    settings.set_theme_style(prefs.style.as_str().into());
    settings.set_text_size(prefs.font_size);
    settings.set_follow_system(prefs.follow_system);
    settings.set_dark_theme(prefs.dark_theme.as_str().into());
    settings.set_light_theme(prefs.light_theme.as_str().into());
}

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
        theme.set_style(spec.style.as_str().into());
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
        theme.set_warning(c[15].color());
        theme.set_link(c[16].color());
        theme.set_font_size(spec.font_size);
        theme.set_avatar_bg(mix(c[4], c[8]).color());
        theme.set_voice_bg(mix(c[1], c[14]).color());
        theme.set_overlay(
            if spec.is_light() {
                Rgba(40, 37, 44, 102)
            } else {
                Rgba(0, 0, 0, 145)
            }
            .color(),
        );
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
