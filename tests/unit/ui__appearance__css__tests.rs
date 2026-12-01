
use super::{MAX_CSS_BYTES, ThemeSpec, parse_css};

#[test]
fn parses_native_variables_comments_and_rgba_without_changing_defaults() {
    let theme = parse_css("/* custom */ :root { --vnox-bg: #123; --vnox-border: #abcd; --vnox-text: #f0eeeaff; --vnox-font-size: 18px; }").unwrap();
    assert_eq!(theme.colors[0], Rgba(17, 34, 51, 255));
    assert_eq!(theme.colors[7], Rgba(170, 187, 204, 221));
    assert_eq!(theme.colors[9], Rgba(240, 238, 234, 255));
    assert_eq!(theme.font_size, 18.0);
    assert_eq!(theme.colors[1], ThemeSpec::builtin("dark").colors[1]);
}

#[test]
fn rejects_executable_external_unknown_and_malformed_input() {
    for invalid in [
        "@import 'https://example.com/x.css';",
        "body { color: #fff; }",
        ":root { --vnox-bg: url(file:///etc/passwd); }",
        ":root { --typo: #fff; }",
        ":root { --vnox-bg: #ggg; }",
        ":root { --vnox-bg: #fff; --vnox-bg: #000; }",
        ":root { --vnox-font-size: NaNpx; }",
        ":root { --vnox-font-size: 200px; }",
        ":root { --vnox-font-size: 1rem; }",
        ":root {}",
        ":root { --vnox-bg: #fff; } body {}",
        "/* unfinished",
    ] {
        assert!(parse_css(invalid).is_err(), "must reject {invalid}");
    }
    assert!(parse_css(&"x".repeat(MAX_CSS_BYTES + 1)).is_err());
}

#[test]
fn built_in_themes_roundtrip_without_color_or_alpha_loss() {
    for mode in super::super::BUILTIN_THEME_IDS {
        let theme = ThemeSpec::builtin(mode);
        assert_eq!(parse_css(&theme.to_css()).unwrap(), theme);
    }
}
use super::Rgba;
