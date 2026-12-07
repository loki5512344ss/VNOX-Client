//! Behavioral contract for local voice tile backgrounds, authored before implementation.
#[path = "../../../src/ui/voice_background/palette.rs"]
mod palette;
#[path = "../../../src/ui/voice_background/storage.rs"]
mod storage;

use std::{collections::HashSet, fs, path::PathBuf};

use storage::{Background, Preferences};

fn luminance(rgb: [u8; 3]) -> f64 {
    let linear = rgb.map(|channel| {
        let value = f64::from(channel) / 255.0;
        if value <= 0.04045 {
            value / 12.92
        } else {
            ((value + 0.055) / 1.055).powf(2.4)
        }
    });
    0.2126 * linear[0] + 0.7152 * linear[1] + 0.0722 * linear[2]
}

fn contrast(first: [u8; 3], second: [u8; 3]) -> f64 {
    let a = luminance(first);
    let b = luminance(second);
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

#[test]
fn empty_and_fully_transparent_avatars_use_the_supplied_fallback() {
    let fallback = [91, 42, 137];
    assert_eq!(palette::dominant_color(&[], fallback), fallback);
    assert_eq!(
        palette::dominant_color(&[[255, 0, 0, 0], [0, 255, 0, 0]], fallback),
        fallback
    );
}

#[test]
fn uniform_opaque_avatar_preserves_its_color() {
    let pixels = [[65, 129, 193, 255]; 16];
    assert_eq!(palette::dominant_color(&pixels, [0, 0, 0]), [65, 129, 193]);
}

#[test]
fn dominant_color_selects_the_most_frequent_opaque_color() {
    let pixels = [
        [32, 96, 160, 255],
        [224, 32, 32, 255],
        [32, 96, 160, 255],
        [32, 96, 160, 255],
    ];
    assert_eq!(palette::dominant_color(&pixels, [0, 0, 0]), [32, 96, 160]);
}

#[test]
fn transparent_padding_does_not_override_visible_avatar_color() {
    let mut pixels = vec![[255, 0, 0, 0]; 100];
    pixels.extend([[32, 96, 160, 255]; 4]);
    assert_eq!(palette::dominant_color(&pixels, [0, 0, 0]), [32, 96, 160]);
}

#[test]
fn dominant_color_ties_are_repeatable_and_independent_of_pixel_order() {
    let mut pixels = [[32, 96, 160, 255], [192, 64, 32, 255]];
    let expected = palette::dominant_color(&pixels, [0, 0, 0]);
    for _ in 0..32 {
        pixels.reverse();
        assert_eq!(palette::dominant_color(&pixels, [0, 0, 0]), expected);
    }
}

#[test]
fn tile_colors_keep_primary_text_readable_for_rgb_cube_and_both_themes() {
    for red in [0, 32, 64, 96, 128, 160, 192, 224, 255] {
        for green in [0, 32, 64, 96, 128, 160, 192, 224, 255] {
            for blue in [0, 32, 64, 96, 128, 160, 192, 224, 255] {
                let seed = [red, green, blue];
                for (light, text) in [(true, [40, 37, 44]), (false, [242, 240, 245])] {
                    let tile = palette::tile_color(seed, light);
                    assert_eq!(palette::tile_color(seed, light), tile);
                    assert!(
                        contrast(tile, text) >= 4.5,
                        "seed {seed:?}, light={light}, tile {tile:?}: contrast {}",
                        contrast(tile, text)
                    );
                }
            }
        }
    }
}

#[test]
fn tile_colors_retain_some_variation_between_avatar_seeds() {
    for light in [true, false] {
        let colors: HashSet<_> = [[224, 32, 32], [32, 224, 32], [32, 32, 224]]
            .map(|seed| palette::tile_color(seed, light))
            .into_iter()
            .collect();
        assert!(
            colors.len() > 1,
            "all avatar seeds collapsed to one tile color"
        );
    }
}

#[test]
fn initials_colors_are_deterministic_for_unicode_and_empty_names() {
    for name in [
        "",
        "Alice",
        "Борис",
        "李明",
        "🙂",
        "A very long display name",
    ] {
        let expected = palette::initials_color(name);
        for _ in 0..32 {
            assert_eq!(palette::initials_color(name), expected);
        }
    }
}

#[test]
fn initials_colors_vary_across_participant_names() {
    let colors: HashSet<_> = [
        "Alice", "Bob", "Charlie", "Dana", "Eve", "Frank", "Grace", "Heidi",
    ]
    .map(palette::initials_color)
    .into_iter()
    .collect();
    assert!(colors.len() >= 3, "participant colors need visible variety");
}

#[test]
fn background_and_preferences_default_to_auto() {
    assert!(Background::default() == Background::Auto);
    assert!(Preferences::default().background == Background::Auto);
}

#[test]
fn preferences_and_every_background_variant_support_serde_roundtrip() {
    for background in [
        Background::Auto,
        Background::Color([12, 34, 56]),
        Background::Image(PathBuf::from("wallpapers/фон с пробелами.png")),
    ] {
        let enum_json = serde_json::to_vec(&background).expect("serialize background");
        let decoded: Background = serde_json::from_slice(&enum_json).expect("decode background");
        assert!(decoded == background);
        let preferences = Preferences { background };
        let json = serde_json::to_vec(&preferences).expect("serialize preferences");
        let decoded: Preferences = serde_json::from_slice(&json).expect("decode preferences");
        assert!(decoded.background == preferences.background);
    }
}

#[test]
fn legacy_empty_preferences_deserialize_to_auto() {
    let preferences: Preferences = serde_json::from_str("{}").expect("legacy preferences");
    assert!(preferences.background == Background::Auto);
}

#[test]
fn missing_preferences_file_returns_default_without_creating_a_file() {
    let temporary = tempfile::tempdir().expect("temporary directory");
    let path = temporary.path().join("missing.json");
    let preferences = Preferences::load(&path).expect("missing file uses defaults");
    assert!(preferences.background == Background::Auto);
    assert!(!path.exists());
}

#[test]
fn legacy_empty_preferences_file_loads_as_auto() {
    let temporary = tempfile::tempdir().expect("temporary directory");
    let path = temporary.path().join("legacy.json");
    fs::write(&path, "{}").expect("write legacy preferences");
    assert!(
        Preferences::load(&path)
            .expect("load legacy file")
            .background
            == Background::Auto
    );
}

#[test]
fn saving_and_loading_real_files_preserves_every_background_variant() {
    let temporary = tempfile::tempdir().expect("temporary directory");
    let path = temporary.path().join("preferences.json");
    let image = temporary.path().join("фон с пробелами.png");
    fs::write(&image, b"local image fixture").expect("write image fixture");
    for background in [
        Background::Auto,
        Background::Color([0, 127, 255]),
        Background::Image(image),
    ] {
        let preferences = Preferences { background };
        preferences.save(&path).expect("save local preferences");
        assert!(path.is_file());
        let loaded = Preferences::load(&path).expect("load saved preferences");
        assert!(loaded.background == preferences.background);
    }
}

#[test]
fn saving_auto_replaces_a_previous_custom_background() {
    let temporary = tempfile::tempdir().expect("temporary directory");
    let path = temporary.path().join("preferences.json");
    Preferences {
        background: Background::Color([40, 80, 120]),
    }
    .save(&path)
    .expect("save custom color");
    Preferences::default().save(&path).expect("reset to auto");
    assert!(
        Preferences::load(&path)
            .expect("load reset preferences")
            .background
            == Background::Auto
    );
}

#[test]
fn malformed_preferences_return_an_error_instead_of_silently_resetting() {
    let temporary = tempfile::tempdir().expect("temporary directory");
    let path = temporary.path().join("broken.json");
    for invalid in ["", "{", "null", "{\"background\":42}"] {
        fs::write(&path, invalid).expect("write malformed preferences");
        assert!(Preferences::load(&path).is_err(), "accepted {invalid:?}");
        assert_eq!(
            fs::read_to_string(&path).expect("read malformed file"),
            invalid
        );
    }
}

#[test]
fn filesystem_errors_are_reported_for_load_and_save() {
    let temporary = tempfile::tempdir().expect("temporary directory");
    assert!(Preferences::load(temporary.path()).is_err());
    assert!(Preferences::default().save(temporary.path()).is_err());
}
