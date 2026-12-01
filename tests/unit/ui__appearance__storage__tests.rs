
use super::{AppearancePreferences, ThemeSpec, export_css, import_css, parse_css};

#[test]
fn new_profiles_default_to_extra_dark_and_explicit_choices_survive() {
    assert_eq!(AppearancePreferences::default().mode, "black");
    assert_eq!(
        serde_json::from_str::<AppearancePreferences>("{}")
            .unwrap()
            .mode,
        "black"
    );
    for id in super::super::BUILTIN_THEME_IDS
        .into_iter()
        .chain(["custom"])
    {
        let json = serde_json::json!({"mode": id}).to_string();
        let prefs: AppearancePreferences = serde_json::from_str(&json).unwrap();
        assert_eq!(prefs.mode, id);
        assert!(prefs.resolve().is_ok(), "{id}");
    }
}

#[test]
fn saved_custom_palette_and_text_size_survive_reload() {
    let directory = std::env::temp_dir().join(format!("vnox-theme-{}", uuid::Uuid::new_v4()));
    let path = directory.join("appearance.json");
    let preferences = AppearancePreferences {
        mode: "custom".into(),
        custom_css: ":root { --vnox-bg: #101010; --vnox-accent: #aabbcc; }".into(),
        font_size: 18.0,
    };
    preferences.save_to(&path).unwrap();
    let loaded = AppearancePreferences::load_from(&path).unwrap();
    assert_eq!(loaded.mode, "custom");
    assert_eq!(loaded.custom_css, preferences.custom_css);
    assert_eq!(loaded.resolve().unwrap(), preferences.resolve().unwrap());
    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn local_theme_import_export_validates_content_and_extension() {
    let directory = std::env::temp_dir().join(format!("vnox-theme-file-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&directory).unwrap();
    let path = directory.join("theme.css");
    let theme = ThemeSpec::builtin("light");
    export_css(&path, &theme).unwrap();
    assert_eq!(parse_css(&import_css(&path).unwrap()).unwrap(), theme);
    std::fs::write(&path, "body { display: none; }").unwrap();
    assert!(import_css(&path).is_err());
    assert!(export_css(&directory.join("theme.json"), &theme).is_err());
    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn invalid_persisted_preferences_are_rejected() {
    let directory =
        std::env::temp_dir().join(format!("vnox-theme-invalid-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&directory).unwrap();
    let path = directory.join("appearance.json");
    for content in [
        "{\"mode\":\"unsupported\"}",
        "{\"font_size\":200}",
        "{\"mode\":\"custom\",\"custom_css\":\"@import 'x'\"}",
    ] {
        std::fs::write(&path, content).unwrap();
        assert!(AppearancePreferences::load_from(&path).is_err());
    }
    std::fs::remove_dir_all(directory).unwrap();
}
