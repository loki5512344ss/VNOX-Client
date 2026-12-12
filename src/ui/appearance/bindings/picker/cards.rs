use slint::{ComponentHandle, ModelRc, VecModel};

use crate::ui::appearance::{BUILTIN_THEME_IDS, ThemeSpec, catalog, files, parse_css};
use crate::ui::slint::{MainWindow, SettingsState, ThemeCardData};

use super::AppearanceHost;

fn card(id: &str, name: &str, spec: &ThemeSpec) -> ThemeCardData {
    let c = spec.colors;
    ThemeCardData {
        id: id.into(),
        name: name.into(),
        light: spec.is_light(),
        background: c[0].color(),
        sidebar: c[1].color(),
        rail: c[2].color(),
        selected: c[6].color(),
        input: c[5].color(),
        ink: c[9].color(),
        accent: c[8].color(),
    }
}

/// Rebuilds the grid: editor, watched file, user files, then built-in themes.
pub(in super::super) fn show(window: &MainWindow, host: &dyn AppearanceHost) {
    let settings = window.global::<SettingsState>();
    let custom =
        parse_css(&host.appearance().custom_css).unwrap_or_else(|_| ThemeSpec::builtin("black"));
    let mut cards = vec![card("custom", "", &custom)];
    let mut errors = Vec::new();
    if let Some(directory) = host.theme_dir() {
        if files::live_path(&directory).exists() {
            match files::load(Some(&directory), files::LIVE_ID) {
                Ok((_, spec)) => cards.push(card(files::LIVE_ID, "theme.json", &spec)),
                Err(error) => errors.push(error),
            }
        }
        for user in files::scan(&directory) {
            match user.theme {
                Ok((name, spec)) => {
                    let id = format!("{}{}", files::FILE_PREFIX, user.file);
                    cards.push(card(&id, &name, &spec));
                }
                Err(error) => errors.push(files::describe(&user.file, &error)),
            }
        }
    }
    cards.extend(
        BUILTIN_THEME_IDS
            .iter()
            .map(|id| card(id, catalog::name(id), &ThemeSpec::builtin(id))),
    );
    let filter = settings.get_theme_filter();
    // The editor card stays reachable under every filter.
    cards.retain(|card| match filter.as_str() {
        "dark" => !card.light || card.id == "custom",
        "light" => card.light || card.id == "custom",
        _ => true,
    });
    settings.set_theme_cards(ModelRc::new(VecModel::from(cards)));
    settings.set_theme_file_errors(errors.join("\n").into());
}
