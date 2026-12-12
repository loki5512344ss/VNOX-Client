//! The theme grid: choosing themes, system mode and live reload of theme files.
use std::rc::Rc;
use std::time::Duration;

use slint::ComponentHandle;

use crate::ui::slint::{MainWindow, SettingsState};

use super::{AppearanceHost, commit, report};

mod cards;
mod selection;
mod watch;
pub(super) use cards::show as show_cards;
pub(super) use selection::select;

const WATCH_INTERVAL: Duration = Duration::from_secs(1);

pub(super) fn wire(window: &MainWindow, host: Rc<dyn AppearanceHost>, persist: bool) {
    let settings = window.global::<SettingsState>();
    let watcher = watch::Watcher::new(window, host.as_ref());
    if let Some(directory) = host.theme_dir() {
        settings.set_theme_folder(
            crate::ui::appearance::files::themes_dir(&directory)
                .to_string_lossy()
                .as_ref()
                .into(),
        );
    }
    show_cards(window, host.as_ref());
    {
        let weak = window.as_weak();
        let host = host.clone();
        settings.on_theme_selected(move |id| {
            if let Some(window) = weak.upgrade() {
                report(
                    &window,
                    select(&window, host.as_ref(), id.as_str(), persist),
                );
            }
        });
    }
    {
        let weak = window.as_weak();
        let host = host.clone();
        settings.on_theme_filter_selected(move |filter| {
            if let Some(window) = weak.upgrade() {
                window.global::<SettingsState>().set_theme_filter(filter);
                show_cards(&window, host.as_ref());
            }
        });
    }
    {
        let weak = window.as_weak();
        let host = host.clone();
        settings.on_follow_system_changed(move |follow| {
            if let Some(window) = weak.upgrade() {
                let result = selection::follow_system(&window, host.as_ref(), follow, persist);
                report(&window, result);
            }
        });
    }
    // The timer lives as long as the callback that it triggers.
    let timer = slint::Timer::default();
    let weak = window.as_weak();
    timer.start(slint::TimerMode::Repeated, WATCH_INTERVAL, move || {
        if let Some(window) = weak.upgrade() {
            window.global::<SettingsState>().invoke_refresh_themes();
        }
    });
    let weak = window.as_weak();
    settings.on_refresh_themes(move || {
        let _keep_running = &timer;
        if let Some(window) = weak.upgrade() {
            watcher.check(&window, host.as_ref(), persist);
        }
    });
}
