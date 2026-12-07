use super::{Language, Preferences, format_in, language_from_locale, text_in};

#[test]
fn locale_resolution_and_invalid_preferences_fall_back() {
    assert_eq!(language_from_locale("ru_RU.UTF-8"), Language::Russian);
    assert_eq!(language_from_locale("ru-UA"), Language::Russian);
    assert_eq!(language_from_locale("pl_PL.UTF-8"), Language::English);
    assert_eq!(
        Preferences {
            language: "uk".into()
        }
        .choice(),
        "system"
    );
    assert_eq!(
        serde_json::from_str::<Preferences>("{}").unwrap().choice(),
        "system"
    );
}
#[test]
fn interpolation_does_not_translate_or_reprocess_untrusted_values() {
    assert_eq!(
        format_in(
            Language::Russian,
            "Connection lost: {reason}",
            &[("reason", "{reason} Reply online".into())]
        ),
        "Соединение потеряно: {reason} Reply online"
    );
    assert_eq!(text_in(Language::English, "Settings"), "Settings");
    assert_eq!(text_in(Language::Russian, "Settings"), "Настройки");
}
