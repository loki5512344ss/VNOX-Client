use super::{BUILTIN_THEME_IDS, Rgba, ThemeSpec};

#[test]
fn primary_theme_palettes_follow_section_7_3_tokens() {
    // Serialized CSS is the public theme boundary; order follows existing COLOR_TOKENS.
    for (id, expected) in [
        (
            "light",
            [
                "#f5f4f2", "#eae8e5", "#dedbd6", "#e2ddd6", "#ffffff", "#ffffff", "#d8d3cb",
                "#7a7580", "#76532b", "#28252c", "#45414b", "#5f5a66", "#6f6a75", "#a32436",
                "#28613b",
            ],
        ),
        (
            "dark",
            [
                "#292b31", "#1d1f25", "#121419", "#373b45", "#30343e", "#323641", "#3b4251",
                "#7d828c", "#d5b58a", "#f2f0f5", "#d4d0da", "#b2aeb9", "#8f8b96", "#ffb4b0",
                "#9ce3b7",
            ],
        ),
        (
            "black",
            [
                "#18181b", "#0f0f11", "#000000", "#2a2a2f", "#202024", "#232327", "#34343a",
                "#6e7380", "#d5b58a", "#f2f0f5", "#d0ccd6", "#a29ea8", "#85818b", "#ffb4b0",
                "#9ce3b7",
            ],
        ),
    ] {
        let actual = ThemeSpec::builtin(id);
        for (index, expected_color) in expected.into_iter().enumerate() {
            assert_eq!(
                actual.colors[index].css(),
                expected_color,
                "{id} token {index}"
            );
        }
    }
}

#[test]
fn primary_themes_keep_primary_secondary_muted_hierarchy_readable() {
    for id in ["light", "dark", "black"] {
        let colors = ThemeSpec::builtin(id).colors;
        let primary = contrast(colors[9], colors[0]);
        let secondary = contrast(colors[10], colors[0]);
        let muted = contrast(colors[11], colors[0]);
        assert!(
            primary > secondary && secondary > muted,
            "{id}: text hierarchy"
        );
        assert!(muted >= 4.5, "{id}: muted text on base {muted:.3}");
        // The darkest selected background is explicitly listed in §7.3.
        let selected_muted = contrast(colors[11], colors[6]);
        assert!(
            selected_muted >= text_contrast_minimum(id, 11, 6),
            "{id}: muted text on selection {selected_muted:.3}"
        );
    }
}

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

fn text_contrast_minimum(theme: &str, foreground: usize, background: usize) -> f64 {
    // §7.3 fixes light muted #5f5a66 and selected #d8d3cb, whose actual WCAG
    // ratio is 4.489 (listed as 4.5 after rounding). Preserve those exact colors
    // with this single-pair allowance; every other text pair still requires 4.5.
    if theme == "light" && foreground == 11 && background == 6 {
        4.48
    } else {
        4.5
    }
}

#[test]
fn every_builtin_keeps_text_status_selection_and_focus_readable() {
    for id in BUILTIN_THEME_IDS {
        let spec = ThemeSpec::builtin(id);
        let c = spec.colors;
        for background in 0..7 {
            // Includes active selections, inputs, hover, muted text and error/success labels.
            // Token 12 is non-interactive text-disabled, explicitly exempt in §7.3.
            for foreground in [8, 9, 10, 11, 13, 14] {
                let ratio = contrast(c[foreground], c[background]);
                assert!(
                    ratio >= text_contrast_minimum(id, foreground, background),
                    "{id}: {foreground} on {background}: {ratio:.3}"
                );
            }
        }
        // §7.3 specifies raw border on bg-surface; other separators use derived Theme.line.
        let border_ratio = contrast(c[7], c[1]);
        assert!(
            border_ratio >= 3.0,
            "{id}: control boundary on surface: {border_ratio:.3}"
        );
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
    let source = include_str!(
        "../../../../../src/ui/slint/settings/pages/personal/appearance-settings.slint"
    );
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
