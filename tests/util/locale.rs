use std::ffi::OsString;
use vnox_client::util::platform::{Environment, locale::locale_from_env};

fn environment(entries: &[(&str, &str)]) -> Environment {
    entries
        .iter()
        .map(|(key, value)| (OsString::from(key), OsString::from(value)))
        .collect()
}

#[test]
fn given_no_locale_when_resolving_then_process_environment_is_not_consulted() {
    assert_eq!(locale_from_env(&Environment::new()), None);
}

#[test]
fn given_all_locale_variables_when_resolving_then_lc_all_has_priority() {
    let env = environment(&[
        ("LC_ALL", "ru_RU.UTF-8@x"),
        ("LC_MESSAGES", "de_DE.UTF-8"),
        ("LANG", "en_US.UTF-8"),
        ("LANGUAGE", "fr_FR:it_IT"),
    ]);
    assert_eq!(locale_from_env(&env).as_deref(), Some("ru-RU"));
}

#[test]
fn given_missing_or_empty_lc_all_when_resolving_then_lc_messages_precedes_lang() {
    for all in [None, Some("")] {
        let mut env = environment(&[("LC_MESSAGES", "de_DE"), ("LANG", "en_US")]);
        if let Some(value) = all {
            env.insert(OsString::from("LC_ALL"), OsString::from(value));
        }
        assert_eq!(locale_from_env(&env).as_deref(), Some("de-DE"));
    }
}

#[test]
fn given_only_lang_or_empty_predecessors_when_resolving_then_lang_is_used() {
    for entries in [
        vec![("LANG", "ru_RU")],
        vec![("LC_ALL", ""), ("LC_MESSAGES", ""), ("LANG", "ru_RU")],
    ] {
        assert_eq!(
            locale_from_env(&environment(&entries)).as_deref(),
            Some("ru-RU")
        );
    }
}

#[test]
fn given_c_or_posix_with_suffixes_when_resolving_then_next_variable_is_tried() {
    for value in ["C", "POSIX", "C.UTF-8", "POSIX@modifier", "C.UTF-8@x"] {
        let env = environment(&[
            ("LC_ALL", value),
            ("LC_MESSAGES", "ru_RU"),
            ("LANG", "en_US"),
        ]);
        assert_eq!(locale_from_env(&env).as_deref(), Some("ru-RU"), "{value}");
        let env = environment(&[("LC_ALL", value), ("LC_MESSAGES", value), ("LANG", "en_US")]);
        assert_eq!(locale_from_env(&env).as_deref(), Some("en-US"), "{value}");
        let env = environment(&[("LC_ALL", value), ("LC_MESSAGES", value), ("LANG", value)]);
        assert_eq!(locale_from_env(&env), None, "{value}");
    }
}

#[test]
fn given_empty_normalized_candidates_when_resolving_then_next_variable_is_tried() {
    for value in ["", ".UTF-8", "@modifier", ".UTF-8@modifier"] {
        let env = environment(&[("LC_ALL", value), ("LC_MESSAGES", value), ("LANG", "ru_RU")]);
        assert_eq!(locale_from_env(&env).as_deref(), Some("ru-RU"), "{value}");
        assert_eq!(locale_from_env(&environment(&[("LANG", value)])), None);
    }
}

#[test]
fn given_locale_spelling_when_normalizing_then_suffixes_and_underscores_are_handled() {
    for (input, expected) in [
        ("ru_RU.UTF-8@x", "ru-RU"),
        ("sr_RS@latin.UTF-8", "sr-RS"),
        ("zh_Hant_TW.UTF-8", "zh-Hant-TW"),
        ("en-US", "en-US"),
        ("RU_ru", "RU-ru"),
        ("ru", "ru"),
        (" ru_RU ", " ru-RU "),
        ("en:ru", "en:ru"),
    ] {
        assert_eq!(
            locale_from_env(&environment(&[("LANG", input)])).as_deref(),
            Some(expected),
            "{input}",
        );
    }
}

#[test]
fn given_language_preferences_when_resolving_then_language_is_ignored_by_policy() {
    assert_eq!(
        locale_from_env(&environment(&[("LANGUAGE", "ru_RU:ru")])),
        None
    );
    assert_eq!(
        locale_from_env(&environment(&[
            ("LANGUAGE", "ru_RU:ru"),
            ("LANG", "en_US.UTF-8")
        ]))
        .as_deref(),
        Some("en-US"),
    );
}

#[cfg(unix)]
#[test]
fn given_non_unicode_locale_when_resolving_then_lower_priority_unicode_value_is_used() {
    use std::os::unix::ffi::OsStringExt;
    let invalid = OsString::from_vec(b"ru_\xffRU".to_vec());
    let mut env = environment(&[("LANG", "ru_RU.UTF-8")]);
    env.insert(OsString::from("LC_ALL"), invalid.clone());
    env.insert(OsString::from("LC_MESSAGES"), invalid.clone());
    assert_eq!(locale_from_env(&env).as_deref(), Some("ru-RU"));
    env.insert(OsString::from("LANG"), invalid);
    assert_eq!(locale_from_env(&env), None);
}
