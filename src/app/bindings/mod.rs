mod audio;
mod chat;
mod connection;
mod home;
mod navigation;
mod profile;
mod shell;

use crate::AppState;
use crate::ui;
use crate::ui::slint::MainWindow;
use std::{cell::RefCell, rc::Rc};

pub(super) use audio::sync_device_models;

pub(crate) fn wire_signals(window: &MainWindow, state: &Rc<RefCell<AppState>>) {
    audio::devices(window, state);
    ui::emoji::wire(window);
    ui::dialogs::server::channels::wire(window, state);
    crate::ui::appearance::wire(window, state, !cfg!(test));
    crate::ui::voice_background::wire(window, !cfg!(test));
    ui::i18n::wire(window, !cfg!(test));
    crate::ui::avatar::wire(window, state, !cfg!(test));
    shell::status_and_draft(window, state);
    connection::address(window, state);
    shell::views(window, state);
    audio::ptt(window, state);
    audio::settings(window, state);
    navigation::wire(window, state);
    ui::nav::bindings::wire(window, state);
    connection::session(window, state);
    chat::send(window, state);
    home::wire(window, state);
    audio::sounds_and_voice(window, state);
    connection::bookmarks(window, state);
    chat::history(window, state);
    shell::close_settings(window, state);
    profile::wire(window, state);
    chat::actions(window, state);
}
