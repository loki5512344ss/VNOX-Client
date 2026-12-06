use super::{BUILTIN_THEME_IDS, Rgba, ThemeSpec};

// WCAG 2.2 relative luminance in sRGB, not a brightness approximation.
fn luminance(color: Rgba) -> f64 {
    let channel = |value: u8| {
        let value = f64::from(value) / 255.0;
        if value <= 0.04045 {
            value / 12.92
        } else {
            ((value + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * channel(color.0) + 0.7152 * channel(color.1) + 0.0722 * channel(color.2)
}

fn contrast(a: Rgba, b: Rgba) -> f64 {
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

#[test]
fn every_builtin_keeps_text_status_selection_and_focus_readable() {
    for id in BUILTIN_THEME_IDS {
        let spec = ThemeSpec::builtin(id);
        let c = spec.colors;
        for background in 0..7 {
            // Includes active selections, inputs, hover, muted text and error/success labels.
            for foreground in [8, 9, 10, 11, 12, 13, 14] {
                let ratio = contrast(c[foreground], c[background]);
                assert!(
                    ratio >= 4.5,
                    "{id}: {foreground} on {background}: {ratio:.3}"
                );
            }
            let ratio = contrast(c[7], c[background]);
            assert!(
                ratio >= 3.0,
                "{id}: control boundary on {background}: {ratio:.3}"
            );
        }
        let on_accent = if spec.is_light() {
            Rgba(255, 255, 255, 255)
        } else {
            Rgba(35, 30, 25, 255)
        };
        assert!(contrast(c[8], on_accent) >= 4.5, "{id}: primary action");
    }
}

#[test]
fn theme_previews_use_the_actual_builtin_palette() {
    let source =
        include_str!("../../src/ui/slint/settings/pages/personal/appearance-settings.slint");
    for id in BUILTIN_THEME_IDS {
        let card = source
            .lines()
            .find(|line| {
                line.contains("ThemeChoice {")
                    && line.contains(&format!("theme-selected(\"{id}\")"))
            })
            .unwrap_or_else(|| panic!("missing theme card {id}"));
        let colors = ThemeSpec::builtin(id).colors;
        for (name, index) in [
            ("background", 0),
            ("sidebar", 1),
            ("rail", 2),
            ("selected", 6),
            ("input", 5),
            ("ink", 9),
            ("accent", 8),
        ] {
            assert!(
                card.contains(&format!("preview-{name}: {};", colors[index].css())),
                "{id}: preview {name}"
            );
        }
    }
}

#[test]
fn builtin_catalog_contains_six_light_and_six_dark_palettes() {
    assert_eq!(
        BUILTIN_THEME_IDS
            .iter()
            .filter(|id| ThemeSpec::builtin(id).is_light())
            .count(),
        6
    );
    assert_eq!(ThemeSpec::builtin("unknown"), ThemeSpec::builtin("black"));
}
