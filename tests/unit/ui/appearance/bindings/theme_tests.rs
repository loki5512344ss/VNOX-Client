//! Theme picker, system mode, user files and the watched theme.json.
use super::*;
use crate::ui::appearance::{Rgba, ThemeSpec};
use crate::ui::slint::{SettingsState, Theme};
use slint::Model;
use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType};
use slint::platform::{Platform, PlatformError, WindowAdapter};
use std::path::PathBuf;

struct Headless;
impl Platform for Headless {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, PlatformError> {
        Ok(MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer))
    }
}

struct Host {
    prefs: RefCell<AppearancePreferences>,
    directory: PathBuf,
}

impl AppearanceHost for Host {
    fn appearance(&self) -> AppearancePreferences {
        self.prefs.borrow().clone()
    }
    fn store_appearance(&self, prefs: AppearancePreferences) {
        *self.prefs.borrow_mut() = prefs;
    }
    fn theme_dir(&self) -> Option<PathBuf> {
        Some(self.directory.clone())
    }
}

fn fixture(
    prepare: impl FnOnce(&std::path::Path) -> AppearancePreferences + Send + 'static,
    check: impl FnOnce(MainWindow, Rc<Host>) + Send + 'static,
) {
    std::thread::spawn(move || {
        slint::platform::set_platform(Box::new(Headless)).unwrap();
        let directory = tempfile::tempdir().unwrap();
        let prefs = prepare(directory.path());
        let host = Rc::new(Host {
            prefs: RefCell::new(prefs),
            directory: directory.path().to_path_buf(),
        });
        let window = MainWindow::new().unwrap();
        wire_host(&window, host.clone(), false);
        check(window, host);
    })
    .join()
    .unwrap();
}

fn card_ids(window: &MainWindow) -> Vec<String> {
    window
        .global::<SettingsState>()
        .get_theme_cards()
        .iter()
        .map(|card| card.id.to_string())
        .collect()
}

fn background(window: &MainWindow) -> slint::Color {
    window.global::<Theme>().get_bg_base()
}

fn rgb(red: u8, green: u8, blue: u8) -> slint::Color {
    Rgba(red, green, blue, 255).color()
}

fn write_live(host: &Host, text: &str) {
    std::fs::write(host.directory.join("theme.json"), text).unwrap();
}

#[test]
fn any_card_applies_at_once_and_filter_splits_by_brightness() {
    fixture(
        |_| AppearancePreferences::default(),
        |window, host| {
            let settings = window.global::<SettingsState>();
            settings.invoke_theme_selected("nord".into());
            assert_eq!(host.appearance().mode, "nord");
            assert_eq!(
                background(&window),
                ThemeSpec::builtin("nord").colors[0].color()
            );
            // Forty built-in themes and the editor card.
            assert_eq!(card_ids(&window).len(), 41);
            for (filter, light) in [("dark", false), ("light", true)] {
                settings.invoke_theme_filter_selected(filter.into());
                let ids = card_ids(&window);
                assert_eq!(ids.len(), 21, "{filter}");
                for id in ids.iter().filter(|id| *id != "custom") {
                    assert_eq!(ThemeSpec::builtin(id).is_light(), light, "{id}");
                }
            }
            settings.invoke_theme_filter_selected("all".into());
            assert_eq!(card_ids(&window).len(), 41);
        },
    );
}

#[test]
fn system_mode_keeps_a_pair_and_follows_the_system_scheme() {
    fixture(
        |_| AppearancePreferences::default(),
        |window, host| {
            let settings = window.global::<SettingsState>();
            settings.set_system_light(false);
            settings.invoke_follow_system_changed(true);
            settings.invoke_theme_selected("nord".into());
            settings.invoke_theme_selected("gruvbox-light".into());
            let prefs = host.appearance();
            assert!(prefs.follow_system);
            assert_eq!(prefs.dark_theme, "nord");
            assert_eq!(prefs.light_theme, "gruvbox-light");
            assert_eq!(
                background(&window),
                ThemeSpec::builtin("nord").colors[0].color()
            );
            settings.set_system_light(true);
            settings.invoke_refresh_themes();
            assert_eq!(
                background(&window),
                ThemeSpec::builtin("gruvbox-light").colors[0].color()
            );
            // Turning the mode off keeps what is on screen.
            settings.invoke_follow_system_changed(false);
            assert_eq!(host.appearance().mode, "gruvbox-light");
            assert!(!host.appearance().follow_system);
        },
    );
}

#[test]
fn watched_file_applies_changes_and_survives_broken_writes() {
    fixture(
        |directory| {
            std::fs::write(
                directory.join("theme.json"),
                r##"{"colors":{"bg":"#101010"}}"##,
            )
            .unwrap();
            AppearancePreferences::default()
        },
        |window, host| {
            let settings = window.global::<SettingsState>();
            assert!(card_ids(&window).contains(&"live".to_owned()));
            settings.invoke_theme_selected("live".into());
            assert_eq!(background(&window), rgb(16, 16, 16));
            write_live(&host, r##"{"colors":{"bg":"#202020"}}"##);
            settings.invoke_refresh_themes();
            assert_eq!(background(&window), rgb(32, 32, 32));
            write_live(&host, r##"{"colors":{"bg":"#30"##);
            settings.invoke_refresh_themes();
            assert_eq!(background(&window), rgb(32, 32, 32), "previous theme stays");
            assert!(settings.get_theme_error().contains("theme.json"));
            std::fs::remove_file(host.directory.join("theme.json")).unwrap();
            settings.invoke_refresh_themes();
            assert_eq!(background(&window), rgb(32, 32, 32));
            write_live(&host, r##"{"colors":{"bg":"#404040"}}"##);
            settings.invoke_refresh_themes();
            assert_eq!(background(&window), rgb(64, 64, 64));
            assert!(settings.get_theme_error().is_empty());
        },
    );
}

#[test]
fn broken_saved_user_theme_starts_with_the_previous_colours_and_an_error() {
    fixture(
        |directory| {
            std::fs::create_dir_all(directory.join("themes")).unwrap();
            std::fs::write(directory.join("themes/mine.json"), "{").unwrap();
            AppearancePreferences {
                mode: "file:mine.json".into(),
                snapshot_css: ":root { --vnox-bg: #123456; }".into(),
                ..AppearancePreferences::default()
            }
        },
        |window, host| {
            let settings = window.global::<SettingsState>();
            assert_eq!(background(&window), rgb(18, 52, 86));
            assert!(settings.get_theme_error().contains("mine.json"));
            assert!(settings.get_theme_file_errors().contains("mine.json"));
            assert!(!card_ids(&window).contains(&"file:mine.json".to_owned()));
            assert_eq!(host.appearance().mode, "file:mine.json", "choice is kept");
        },
    );
}

#[test]
fn imported_theme_becomes_a_card_and_is_selected() {
    fixture(
        |_| AppearancePreferences::default(),
        |window, host| {
            let source = tempfile::tempdir().unwrap();
            let path = source.path().join("gift.json");
            std::fs::write(&path, r##"{"name":"Gift","colors":{"bg":"#252525"}}"##).unwrap();
            let settings = window.global::<SettingsState>();
            settings.invoke_import_theme(path.to_string_lossy().as_ref().into());
            assert!(settings.get_theme_error().is_empty());
            assert_eq!(host.appearance().mode, "file:gift.json");
            assert!(card_ids(&window).contains(&"file:gift.json".to_owned()));
            assert_eq!(background(&window), rgb(37, 37, 37));
            let out = source.path().join("copy.css");
            settings.invoke_export_theme(out.to_string_lossy().as_ref().into());
            assert!(std::fs::read_to_string(out).unwrap().contains("#252525"));
        },
    );
}
