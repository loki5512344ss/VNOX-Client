//! Maps a published colour scheme onto the interface tokens. Backgrounds are kept
//! close to the source; text colours are moved towards white or black only as far
//! as needed to stay readable (4.5:1) on every background.
use super::super::Rgba;
use super::super::css::parse_color;
use super::Sourced;

const WHITE: Rgba = Rgba(255, 255, 255, 255);
const BLACK: Rgba = Rgba(0, 0, 0, 255);
/// Text drawn on accent fills in dark themes (light themes use white).
const DARK_ON_ACCENT: Rgba = Rgba(35, 30, 25, 255);
const TEXT_CONTRAST: f32 = 4.55;
const EDGE_CONTRAST: f32 = 3.05;

fn luminance(color: Rgba) -> f32 {
    let channel = |value: u8| {
        let value = f32::from(value) / 255.0;
        if value <= 0.04045 {
            value / 12.92
        } else {
            ((value + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * channel(color.0) + 0.7152 * channel(color.1) + 0.0722 * channel(color.2)
}

fn contrast(a: Rgba, b: Rgba) -> f32 {
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

fn mix(from: Rgba, to: Rgba, amount: f32) -> Rgba {
    let channel = |a: u8, b: u8| {
        (f32::from(a) + (f32::from(b) - f32::from(a)) * amount)
            .round()
            .clamp(0.0, 255.0) as u8
    };
    Rgba(
        channel(from.0, to.0),
        channel(from.1, to.1),
        channel(from.2, to.2),
        255,
    )
}

/// Moves `color` towards `target` in small steps until `done` accepts it.
fn approach(color: Rgba, target: Rgba, done: impl Fn(Rgba) -> bool) -> Rgba {
    (0..=50)
        .map(|step| mix(color, target, step as f32 / 50.0))
        .find(|candidate| done(*candidate))
        .unwrap_or(target)
}

pub(super) fn colors(source: &Sourced) -> [Rgba; 17] {
    let color = |hex: &str| parse_color(hex).unwrap_or(BLACK);
    let light = source.light;
    // The strongest possible text colour for this brightness.
    let pole = if light { BLACK } else { WHITE };
    let bg = color(&source.bg);
    // A background must leave enough headroom for coloured text.
    let headroom = if light { 14.0 } else { 11.0 };
    let calm = |value: Rgba| approach(value, bg, |c| contrast(c, pole) >= headroom);
    // Some schemes publish a single background: shade the panels so they stay distinct.
    let shade =
        |value: Rgba, amount: f32| mix(value, BLACK, if light { amount / 4.0 } else { amount });
    let mut surface = color(&source.surface);
    if surface == bg {
        surface = shade(bg, 0.16);
    }
    let mut rail = color(&source.rail);
    if rail == bg {
        rail = shade(surface, 0.2);
    }
    let surface = calm(surface);
    let rail = calm(rail);
    let selected = calm(color(&source.selected));
    let hover = calm(mix(surface, selected, 0.65));
    let (elevated, input) = if light {
        (mix(bg, WHITE, 0.6), mix(bg, WHITE, 0.75))
    } else {
        (calm(mix(bg, selected, 0.45)), calm(mix(bg, selected, 0.6)))
    };
    let backgrounds = [bg, surface, rail, hover, elevated, input, selected];
    let readable = |hex: &str| {
        approach(color(hex), pole, |c| {
            backgrounds
                .iter()
                .all(|background| contrast(c, *background) >= TEXT_CONTRAST)
        })
    };
    let on_accent = if light { WHITE } else { DARK_ON_ACCENT };
    let accent = approach(readable(&source.accent), pole, |c| {
        contrast(c, on_accent) >= TEXT_CONTRAST
    });
    let mut text = [
        readable(&source.text),
        readable(&source.secondary),
        readable(&source.muted),
    ];
    // Primary, secondary and muted must stay in that order of emphasis.
    text.sort_by(|a, b| contrast(*b, bg).total_cmp(&contrast(*a, bg)));
    let [primary, secondary, muted] = text;
    let border = approach(mix(surface, primary, 0.4), pole, |c| {
        contrast(c, surface) >= EDGE_CONTRAST
    });
    [
        bg,
        surface,
        rail,
        hover,
        elevated,
        input,
        selected,
        border,
        accent,
        primary,
        secondary,
        muted,
        mix(muted, bg, 0.3),
        readable(&source.red),
        readable(&source.green),
        readable(&source.yellow),
        readable(&source.blue),
    ]
}
