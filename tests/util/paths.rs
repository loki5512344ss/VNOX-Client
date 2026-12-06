use std::ffi::{OsStr, OsString};
use std::path::PathBuf;
use vnox_client::util::platform::{Environment, Platform, paths};

fn environment(entries: &[(&str, &str)]) -> Environment {
    entries
        .iter()
        .map(|(key, value)| (OsString::from(key), OsString::from(value)))
        .collect()
}

// Path equality normalizes some separators; compare the actual stored spelling.
fn assert_path(actual: Option<PathBuf>, expected: Option<&OsStr>) {
    assert_eq!(actual.as_deref().map(|path| path.as_os_str()), expected);
}

fn assert_directories(env: &Environment, platform: Platform, expected: [Option<&str>; 4]) {
    let actual = [
        paths::home_dir_from_env(env, platform),
        paths::config_dir_from_env(env, platform),
        paths::data_dir_from_env(env, platform),
        paths::data_local_dir_from_env(env, platform),
    ];
    for (actual, expected) in actual.into_iter().zip(expected) {
        assert_path(actual, expected.map(OsStr::new));
    }
}

// Match dirs 7's single native join, including its separator choice on Windows.
fn assert_home_directories(env: &Environment, platform: Platform, home: &str, suffixes: [&str; 3]) {
    assert_path(
        paths::home_dir_from_env(env, platform),
        Some(OsStr::new(home)),
    );
    let actual = [
        paths::config_dir_from_env(env, platform),
        paths::data_dir_from_env(env, platform),
        paths::data_local_dir_from_env(env, platform),
    ];
    for (actual, suffix) in actual.into_iter().zip(suffixes) {
        let expected = PathBuf::from(home).join(suffix);
        assert_path(actual, Some(expected.as_os_str()));
    }
}

#[test]
fn given_no_environment_when_projecting_any_platform_then_no_process_home_leaks_in() {
    for platform in [Platform::Linux, Platform::MacOs, Platform::Windows] {
        assert_directories(&Environment::new(), platform, [None; 4]);
        let empty = environment(&[
            ("HOME", ""),
            ("USERPROFILE", ""),
            ("APPDATA", ""),
            ("LOCALAPPDATA", ""),
        ]);
        assert_directories(&empty, platform, [None; 4]);
    }
}

#[test]
fn given_linux_home_when_xdg_absent_then_standard_user_directories_are_joined() {
    assert_home_directories(
        &environment(&[("HOME", "/home/alice")]),
        Platform::Linux,
        "/home/alice",
        [".config", ".local/share", ".local/share"],
    );
}

#[test]
fn given_absolute_xdg_when_home_missing_or_empty_then_each_override_is_independent() {
    for home in [None, Some("")] {
        let mut env = environment(&[("XDG_CONFIG_HOME", "/config"), ("XDG_DATA_HOME", "/data")]);
        if let Some(home) = home {
            env.insert(OsString::from("HOME"), OsString::from(home));
        }
        assert_directories(
            &env,
            Platform::Linux,
            [None, Some("/config"), Some("/data"), Some("/data")],
        );
        env.remove(OsStr::new("XDG_CONFIG_HOME"));
        assert_directories(
            &env,
            Platform::Linux,
            [None, None, Some("/data"), Some("/data")],
        );
        env.remove(OsStr::new("XDG_DATA_HOME"));
        env.insert(OsString::from("XDG_CONFIG_HOME"), OsString::from("/config"));
        assert_directories(&env, Platform::Linux, [None, Some("/config"), None, None]);
    }
}

#[test]
fn given_empty_or_relative_xdg_when_projecting_linux_then_home_fallback_is_used() {
    for value in [
        "",
        "relative",
        "~/config",
        " /config",
        r"C:\config",
        r"\config",
    ] {
        let env = environment(&[
            ("HOME", "/home/alice"),
            ("XDG_CONFIG_HOME", value),
            ("XDG_DATA_HOME", value),
        ]);
        assert_home_directories(
            &env,
            Platform::Linux,
            "/home/alice",
            [".config", ".local/share", ".local/share"],
        );
        let mut no_home = env;
        no_home.remove(OsStr::new("HOME"));
        assert_directories(&no_home, Platform::Linux, [None; 4]);
    }
}

#[test]
fn given_absolute_xdg_spellings_when_projecting_linux_then_bytes_are_not_cleaned() {
    for value in ["/", "/a/../b", "/a//b/", "/tmp/path ", "/~literal"] {
        assert_directories(
            &environment(&[("XDG_CONFIG_HOME", value), ("XDG_DATA_HOME", value)]),
            Platform::Linux,
            [None, Some(value), Some(value), Some(value)],
        );
    }
}

#[test]
fn given_relative_home_when_projecting_unix_then_it_is_retained_without_validation() {
    let env = environment(&[("HOME", "relative-home")]);
    assert_home_directories(
        &env,
        Platform::Linux,
        "relative-home",
        [".config", ".local/share", ".local/share"],
    );
    assert_home_directories(
        &env,
        Platform::MacOs,
        "relative-home",
        ["Library/Application Support"; 3],
    );
}

#[test]
fn given_lexical_home_when_projecting_unix_then_home_and_joined_spelling_survive() {
    let env = environment(&[("HOME", "/home//alice/../alice ")]);
    assert_home_directories(
        &env,
        Platform::Linux,
        "/home//alice/../alice ",
        [".config", ".local/share", ".local/share"],
    );
}

#[test]
fn given_macos_home_and_xdg_when_projecting_then_application_support_wins() {
    assert_home_directories(
        &environment(&[
            ("HOME", "/Users/alice"),
            ("XDG_CONFIG_HOME", "/ignored-config"),
            ("XDG_DATA_HOME", "/ignored-data"),
            ("USERPROFILE", r"C:\ignored"),
        ]),
        Platform::MacOs,
        "/Users/alice",
        ["Library/Application Support"; 3],
    );
    for home in [None, Some("")] {
        let mut env = environment(&[("XDG_CONFIG_HOME", "/config"), ("XDG_DATA_HOME", "/data")]);
        if let Some(home) = home {
            env.insert(OsString::from("HOME"), OsString::from(home));
        }
        assert_directories(&env, Platform::MacOs, [None; 4]);
    }
}

#[test]
fn given_windows_redirected_environment_when_projecting_then_values_are_verbatim() {
    assert_directories(
        &environment(&[
            ("USERPROFILE", r"C:\Users\Alice"),
            ("APPDATA", r"\\server\profiles\Alice\Roaming\"),
            ("LOCALAPPDATA", r"D:\local\..\Alice "),
            ("HOME", "/ignored"),
            ("XDG_CONFIG_HOME", "/ignored-config"),
            ("XDG_DATA_HOME", "/ignored-data"),
        ]),
        Platform::Windows,
        [
            Some(r"C:\Users\Alice"),
            Some(r"\\server\profiles\Alice\Roaming\"),
            Some(r"\\server\profiles\Alice\Roaming\"),
            Some(r"D:\local\..\Alice "),
        ],
    );
}

#[test]
fn given_windows_missing_or_empty_variables_when_projecting_then_no_home_is_invented() {
    let mut env = environment(&[
        ("HOME", "/ignored"),
        ("HOMEDRIVE", "C:"),
        ("HOMEPATH", r"\Users\Alice"),
        ("XDG_CONFIG_HOME", "/ignored"),
        ("XDG_DATA_HOME", "/ignored"),
    ]);
    assert_directories(&env, Platform::Windows, [None; 4]);
    for key in ["USERPROFILE", "APPDATA", "LOCALAPPDATA"] {
        env.insert(OsString::from(key), OsString::new());
    }
    assert_directories(&env, Platform::Windows, [None; 4]);
    env.insert(
        OsString::from("APPDATA"),
        OsString::from("relative-roaming"),
    );
    assert_directories(
        &env,
        Platform::Windows,
        [
            None,
            Some("relative-roaming"),
            Some("relative-roaming"),
            None,
        ],
    );
    env.remove(OsStr::new("APPDATA"));
    env.insert(
        OsString::from("USERPROFILE"),
        OsString::from("relative-profile"),
    );
    env.insert(
        OsString::from("LOCALAPPDATA"),
        OsString::from("relative-local"),
    );
    assert_directories(
        &env,
        Platform::Windows,
        [Some("relative-profile"), None, None, Some("relative-local")],
    );
}

#[cfg(unix)]
#[test]
fn given_non_unicode_paths_when_projecting_then_os_bytes_are_preserved() {
    use std::os::unix::ffi::OsStringExt;
    let home = OsString::from_vec(b"/home/\xffalice".to_vec());
    let mut env = Environment::from([(OsString::from("HOME"), home.clone())]);
    for platform in [Platform::Linux, Platform::MacOs] {
        assert_path(paths::home_dir_from_env(&env, platform), Some(&home));
        let suffix = if platform == Platform::Linux {
            ".config"
        } else {
            "Library/Application Support"
        };
        let expected = PathBuf::from(&home).join(suffix);
        assert_path(
            paths::config_dir_from_env(&env, platform),
            Some(expected.as_os_str()),
        );
        let suffix = if platform == Platform::Linux {
            ".local/share"
        } else {
            "Library/Application Support"
        };
        let expected = PathBuf::from(&home).join(suffix);
        assert_path(
            paths::data_dir_from_env(&env, platform),
            Some(expected.as_os_str()),
        );
        assert_path(
            paths::data_local_dir_from_env(&env, platform),
            Some(expected.as_os_str()),
        );
    }
    let xdg = OsString::from_vec(b"/override/\xfe//end ".to_vec());
    for key in ["XDG_CONFIG_HOME", "XDG_DATA_HOME"] {
        env.insert(OsString::from(key), xdg.clone());
    }
    for actual in [
        paths::config_dir_from_env(&env, Platform::Linux),
        paths::data_dir_from_env(&env, Platform::Linux),
        paths::data_local_dir_from_env(&env, Platform::Linux),
    ] {
        assert_path(actual, Some(&xdg));
    }
}
