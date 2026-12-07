#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
mod app;
mod ui;

pub use app::AppState;
use vnox_client::{crypto, net, proto};

#[cfg(test)]
use app::wire_signals;
#[cfg(test)]
use std::{cell::RefCell, rc::Rc};
#[cfg(test)]
use ui::slint::MainWindow;
#[cfg(test)]
use ui::state::{ConnState, UiState};
#[cfg(test)]
use vnox_client::crypto::identity;

fn main() -> anyhow::Result<()> {
    app::run()
}

#[cfg(test)]
#[path = "../tests/unit/main/ui_smoke/mod.rs"]
mod ui_smoke;
