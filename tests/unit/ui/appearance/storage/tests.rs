use super::{AppearancePreferences, ThemeSpec};

#[test]
fn legacy_preset_files_keep_their_saved_choice_and_text_size() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("appearance.json");
    // Literal persisted IDs, deliberately independent of the redesigned card catalog.
    for id in [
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
    ] {
        std::fs::write(&path, format!(r#"{{"mode":"{id}","font_size":18.0}}"#)).unwrap();
        let loaded = AppearancePreferences::load_from(&path).unwrap();
        assert_eq!(loaded.mode, id);
        assert_eq!(loaded.font_size, 18.0);
        let resolved = loaded.resolve().unwrap();
        let mut expected = ThemeSpec::builtin(id);
        expected.font_size = 18.0;
        assert_eq!(resolved, expected, "legacy preset {id}");
    }
}

#[test]
fn legacy_custom_css_without_new_tokens_loads_without_rewriting() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("appearance.json");
    let css = ":root { --vnox-bg: #123456; --vnox-accent: #abcdef; --vnox-text: #fedcba; }";
    let json = serde_json::json!({"mode": "custom", "custom_css": css, "font_size": 20.0});
    let bytes = serde_json::to_vec(&json).unwrap();
    std::fs::write(&path, &bytes).unwrap();
    let loaded = AppearancePreferences::load_from(&path).unwrap();
    assert_eq!(loaded.mode, "custom");
    assert_eq!(loaded.custom_css, css);
    let resolved = loaded.resolve().unwrap();
    assert_eq!(resolved.colors[0], super::super::Rgba(18, 52, 86, 255));
    assert_eq!(resolved.colors[8], super::super::Rgba(171, 205, 239, 255));
    assert_eq!(resolved.colors[9], super::super::Rgba(254, 220, 186, 255));
    assert_eq!(resolved.font_size, 20.0);
    assert_eq!(std::fs::read(&path).unwrap(), bytes);
}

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
        ..AppearancePreferences::default()
    };
    preferences.save_to(&path).unwrap();
    let loaded = AppearancePreferences::load_from(&path).unwrap();
    assert_eq!(loaded.mode, "custom");
    assert_eq!(loaded.custom_css, preferences.custom_css);
    assert_eq!(loaded.resolve().unwrap(), preferences.resolve().unwrap());
    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn legacy_preferences_without_style_default_to_minimal_and_modern_survives() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("appearance.json");
    std::fs::write(&path, r#"{"mode":"light","font_size":16.0}"#).unwrap();
    let loaded = AppearancePreferences::load_from(&path).unwrap();
    assert_eq!(loaded.style, "minimal");
    assert_eq!(loaded.resolve().unwrap().style, "minimal");

    std::fs::write(&path, r#"{"mode":"light","style":"modern"}"#).unwrap();
    let loaded = AppearancePreferences::load_from(&path).unwrap();
    assert_eq!(loaded.style, "modern");
    assert_eq!(loaded.resolve().unwrap().style, "modern");
}

#[test]
fn unknown_style_is_rejected() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("appearance.json");
    std::fs::write(&path, r#"{"mode":"black","style":"fancy"}"#).unwrap();
    assert!(AppearancePreferences::load_from(&path).is_err());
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

#[test]
fn legacy_preferences_gain_a_default_system_pair_without_enabling_it() {
    let loaded: AppearancePreferences = serde_json::from_str(r#"{"mode":"sage"}"#).unwrap();
    assert!(!loaded.follow_system);
    assert_eq!(loaded.dark_theme, "black");
    assert_eq!(loaded.light_theme, "light");
    assert_eq!(loaded.active_theme(true), "sage");
}

#[test]
fn system_pair_survives_reload_and_picks_by_scheme() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("appearance.json");
    let preferences = AppearancePreferences {
        follow_system: true,
        dark_theme: "dracula".into(),
        light_theme: "tomorrow".into(),
        ..AppearancePreferences::default()
    };
    preferences.save_to(&path).unwrap();
    let loaded = AppearancePreferences::load_from(&path).unwrap();
    assert_eq!(loaded.active_theme(false), "dracula");
    assert_eq!(loaded.active_theme(true), "tomorrow");
    let light = loaded.resolve_in(None, true).unwrap();
    assert_eq!(light.spec.colors, ThemeSpec::builtin("tomorrow").colors);
    assert!(light.warning.is_none());
}

#[test]
fn user_theme_is_read_from_its_file_and_falls_back_to_the_snapshot() {
    let config = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(config.path().join("themes")).unwrap();
    let file = config.path().join("themes/mine.css");
    std::fs::write(&file, ":root { --vnox-bg: #010203; }").unwrap();
    let preferences = AppearancePreferences {
        mode: "file:mine.css".into(),
        snapshot_css: ":root { --vnox-bg: #040506; }".into(),
        font_size: 18.0,
        ..AppearancePreferences::default()
    };
    let resolved = preferences.resolve_in(Some(config.path()), false).unwrap();
    assert_eq!(resolved.spec.colors[0].css(), "#010203");
    assert_eq!(resolved.spec.font_size, 18.0);
    std::fs::remove_file(&file).unwrap();
    let resolved = preferences.resolve_in(Some(config.path()), false).unwrap();
    assert_eq!(resolved.spec.colors[0].css(), "#040506");
    assert!(resolved.warning.unwrap().contains("mine.css"));
}

#[test]
fn theme_references_cannot_leave_the_theme_directory() {
    for mode in [
        "file:../secret.json",
        "file:/etc/x.css",
        "file:",
        "file:a.txt",
    ] {
        let preferences = AppearancePreferences {
            mode: mode.into(),
            ..AppearancePreferences::default()
        };
        assert!(preferences.resolve().is_err(), "{mode}");
    }
}
