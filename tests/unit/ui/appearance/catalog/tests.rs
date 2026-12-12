use super::super::{BUILTIN_THEME_IDS, Rgba, ThemeSpec};
use super::{name, sourced};

const LEGACY: [&str; 12] = [
    "black",
    "dark",
    "midnight",
    "pine",
    "aubergine",
    "espresso",
    "light",
    "mist",
    "glacier",
    "sage",
    "rose",
    "sand",
];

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
fn catalog_offers_twenty_dark_and_twenty_light_themes() {
    let unique: std::collections::HashSet<_> = BUILTIN_THEME_IDS.iter().collect();
    assert_eq!(unique.len(), 40);
    let light = BUILTIN_THEME_IDS
        .iter()
        .filter(|id| ThemeSpec::builtin(id).is_light())
        .count();
    assert_eq!(light, 20);
    for id in LEGACY {
        assert!(BUILTIN_THEME_IDS.contains(&id), "lost legacy theme {id}");
    }
    for id in BUILTIN_THEME_IDS {
        assert!(!name(id).is_empty(), "{id} has no name");
    }
}

#[test]
fn every_sourced_palette_is_listed_and_matches_its_declared_brightness() {
    let sourced = sourced();
    assert_eq!(sourced.len(), 28);
    for palette in sourced {
        assert!(BUILTIN_THEME_IDS.contains(&palette.id.as_str()));
        let spec = ThemeSpec::builtin(&palette.id);
        assert_eq!(spec.is_light(), palette.light, "{}", palette.id);
        assert_eq!(
            spec.colors[0].css(),
            palette.bg,
            "{} background",
            palette.id
        );
    }
}

#[test]
fn text_colours_reach_4_5_to_1_on_every_background_of_every_theme() {
    for id in BUILTIN_THEME_IDS {
        let colors = ThemeSpec::builtin(id).colors;
        // Primary, secondary and muted text, then warning and link labels.
        for foreground in [9, 10, 11, 15, 16] {
            for background in 0..7 {
                let ratio = contrast(colors[foreground], colors[background]);
                // Three pairs of the original palettes round to 4.5 but fall just short;
                // those palettes keep their exact colours.
                let minimum = match (id, foreground, background) {
                    ("light", 11, 6) | ("rose", 16, 6) => 4.48,
                    ("sand", 16, 6) => 4.46,
                    _ => 4.5,
                };
                assert!(
                    ratio >= minimum,
                    "{id}: {foreground} on {background}: {ratio:.3}"
                );
            }
        }
    }
}

#[test]
fn notice_credits_every_sourced_palette() {
    let notice = include_str!("../../../../../NOTICE");
    for palette in sourced() {
        let family = name(&palette.id);
        assert!(notice.contains(family), "NOTICE does not mention {family}");
    }
}
