//! Polls theme files and the system colour scheme, applying changes on the fly.
use std::cell::RefCell;

use slint::ComponentHandle;

use crate::ui::appearance::files::{self, Contents};
use crate::ui::slint::{MainWindow, SettingsState};

use super::super::apply_main;
use super::{AppearanceHost, show_cards};

#[derive(PartialEq)]
struct Seen {
    files: Contents,
    system_light: bool,
}

fn look(window: &MainWindow, host: &dyn AppearanceHost) -> Seen {
    Seen {
        files: host
            .theme_dir()
            .map(|directory| files::contents(&directory))
            .unwrap_or_default(),
        system_light: window.global::<SettingsState>().get_system_light(),
    }
}

pub(super) struct Watcher(RefCell<Seen>);

impl Watcher {
    pub(super) fn new(window: &MainWindow, host: &dyn AppearanceHost) -> Self {
        Self(RefCell::new(look(window, host)))
    }

    pub(super) fn check(&self, window: &MainWindow, host: &dyn AppearanceHost, persist: bool) {
        let now = look(window, host);
        let (files_changed, scheme_changed) = {
            let seen = self.0.borrow();
            (
                seen.files != now.files,
                seen.system_light != now.system_light,
            )
        };
        if !files_changed && !scheme_changed {
            return;
        }
        let system_light = now.system_light;
        *self.0.borrow_mut() = now;
        if files_changed {
            show_cards(window, host);
        }
        let prefs = host.appearance();
        let from_file = files::is_reference(prefs.active_theme(system_light));
        if (files_changed && from_file) || (scheme_changed && prefs.follow_system) {
            reapply(window, host, system_light, persist);
        }
    }
}

/// Applies the saved choice again. An unsaved preview in the editor wins.
fn reapply(window: &MainWindow, host: &dyn AppearanceHost, system_light: bool, persist: bool) {
    let settings = window.global::<SettingsState>();
    if settings.get_theme_preview() {
        return;
    }
    let mut prefs = host.appearance();
    let Ok(resolved) = prefs.resolve_in(host.theme_dir().as_deref(), system_light) else {
        return;
    };
    apply_main(window, &resolved.spec);
    if settings.get_theme_mode() != "custom" {
        settings.set_theme_mode(prefs.active_theme(system_light).into());
    }
    if resolved.warning.is_none() {
        let css = resolved.spec.to_css();
        if css != prefs.snapshot_css {
            prefs.snapshot_css = css;
            if persist && let Err(error) = prefs.save() {
                tracing::warn!(%error, "could not save theme preferences");
            }
            host.store_appearance(prefs);
        }
    }
    settings.set_theme_error(resolved.warning.unwrap_or_default().into());
}
