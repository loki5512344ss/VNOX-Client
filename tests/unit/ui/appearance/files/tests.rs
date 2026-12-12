use super::super::{MAX_CSS_BYTES, Rgba, ThemeSpec};
use super::{export, import, parse_theme, read_theme, scan, themes_dir};

#[test]
fn json_theme_takes_listed_colours_and_inherits_the_rest_by_brightness() {
    let dark = r##"{"name":"Night","colors":{"bg":"#101010","accent":"#abcdef"}}"##;
    let (name, spec) = parse_theme("night.json", dark).unwrap();
    assert_eq!(name, "Night");
    assert_eq!(spec.colors[0], Rgba(16, 16, 16, 255));
    assert_eq!(spec.colors[8], Rgba(171, 205, 239, 255));
    assert_eq!(spec.colors[9], ThemeSpec::builtin("dark").colors[9]);

    let light = r##"{"colors":{"bg":"#fafafa"}}"##;
    let (name, spec) = parse_theme("paper.json", light).unwrap();
    assert_eq!(name, "paper");
    assert_eq!(spec.colors[9], ThemeSpec::builtin("light").colors[9]);
}

#[test]
fn css_theme_is_named_after_its_file() {
    let (name, spec) = parse_theme("moss.css", ":root { --vnox-bg: #123456; }").unwrap();
    assert_eq!(name, "moss");
    assert_eq!(spec.colors[0], Rgba(18, 52, 86, 255));
}

#[test]
fn broken_themes_are_reported_not_applied() {
    for broken in [
        "",
        "{",
        "[]",
        r##"{"colors":{}}"##,
        r##"{"colors":{"bg":"red"}}"##,
        r##"{"colors":{"bg":5}}"##,
        r##"{"colors":{"backgruond":"#000000"}}"##,
        r##"{"colours":{"bg":"#000000"}}"##,
    ] {
        let error = parse_theme("x.json", broken).unwrap_err();
        assert!(!error.is_empty(), "{broken}");
    }
    let huge = format!(
        r##"{{"colors":{{"bg":"#000"}},"name":"{}"}}"##,
        "x".repeat(MAX_CSS_BYTES)
    );
    assert!(parse_theme("x.json", &huge).is_err());
    assert!(parse_theme("x.txt", ":root { --vnox-bg: #000; }").is_err());
}

#[test]
fn directory_scan_lists_themes_in_order_and_keeps_errors_per_file() {
    let config = tempfile::tempdir().unwrap();
    assert!(scan(config.path()).is_empty(), "missing directory is fine");
    let themes = themes_dir(config.path());
    std::fs::create_dir_all(themes.join("nested.css")).unwrap();
    std::fs::write(themes.join("b.json"), "{").unwrap();
    std::fs::write(themes.join("a.css"), ":root { --vnox-bg: #000; }").unwrap();
    std::fs::write(themes.join("c.JSON"), r##"{"colors":{"bg":"#fff"}}"##).unwrap();
    std::fs::write(themes.join("readme.txt"), "hello").unwrap();
    std::fs::write(themes.join("d.css"), [0xff, 0xfe]).unwrap();
    let found = scan(config.path());
    let files: Vec<_> = found.iter().map(|theme| theme.file.as_str()).collect();
    assert_eq!(files, ["a.css", "b.json", "c.JSON", "d.css"]);
    assert!(found[0].theme.is_ok());
    assert!(found[1].theme.is_err());
    assert!(found[2].theme.is_ok());
    assert!(found[3].theme.is_err());
}

#[test]
fn exported_json_and_css_read_back_with_the_same_colours() {
    let directory = tempfile::tempdir().unwrap();
    let theme = ThemeSpec::builtin("nord");
    for file in ["shared.json", "shared.css"] {
        let path = directory.path().join("out").join(file);
        export(&path, &theme).unwrap();
        assert_eq!(read_theme(&path).unwrap().1.colors, theme.colors, "{file}");
    }
    assert!(export(&directory.path().join("shared.txt"), &theme).is_err());
}

#[test]
fn import_copies_into_the_theme_directory_without_overwriting() {
    let source = tempfile::tempdir().unwrap();
    let config = tempfile::tempdir().unwrap();
    let path = source.path().join("friend.json");
    std::fs::write(&path, r##"{"colors":{"bg":"#111111"}}"##).unwrap();
    assert_eq!(import(&path, config.path()).unwrap(), "friend.json");
    // The same content again reuses the installed file.
    assert_eq!(import(&path, config.path()).unwrap(), "friend.json");
    std::fs::write(&path, r##"{"colors":{"bg":"#222222"}}"##).unwrap();
    assert_eq!(import(&path, config.path()).unwrap(), "friend-2.json");
    let installed = themes_dir(config.path()).join("friend.json");
    assert!(
        std::fs::read_to_string(&installed)
            .unwrap()
            .contains("#111111")
    );
    // Importing an already installed file selects it as is.
    assert_eq!(import(&installed, config.path()).unwrap(), "friend.json");
}

#[test]
fn import_of_a_broken_file_writes_nothing() {
    let source = tempfile::tempdir().unwrap();
    let config = tempfile::tempdir().unwrap();
    let path = source.path().join("bad.css");
    std::fs::write(&path, "body { display: none; }").unwrap();
    assert!(import(&path, config.path()).is_err());
    assert!(import(&source.path().join("absent.json"), config.path()).is_err());
    assert!(scan(config.path()).is_empty());
}
