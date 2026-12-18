//! Real gateway metadata editing with correlated replies and session-fenced requests.
use crate::AppState;
use crate::proto::types::NetCommand;
use crate::proto::types::NetEvent;
use crate::ui::slint::MainWindow;
use crate::ui::state::ConnState;
use crate::ui::state::UiState;
use slint::ComponentHandle;
use std::{
    cell::RefCell,
    rc::Rc,
    time::{Duration, Instant},
};
#[derive(Clone)]
struct Metadata {
    name: String,
    description: String,
}
struct Pending {
    id: String,
    started: Instant,
    update: bool,
}
/// Session-local metadata cache and unsaved server-settings draft.
#[derive(Default)]
pub struct ServerSettingsState {
    open: bool,
    metadata: Option<Metadata>,
    name: String,
    description: String,
    dirty: bool,
    pending: Option<Pending>,
    error: String,
}
fn allowed(ui: &UiState) -> bool {
    crate::ui::dialogs::server::channels::allowed(ui) && ui.node_settings_supported
}
fn invalid_char(c: char) -> bool {
    matches!(c, '\u{061c}' | '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
}
fn valid(name: &str, description: &str) -> bool {
    (1..=100).contains(&name.trim().chars().count())
        && !name.chars().any(|c| c.is_control() || invalid_char(c))
        && description.trim().chars().count() <= 2000
        && !description
            .chars()
            .any(|c| (c.is_control() && c != '\n' && c != '\t') || invalid_char(c))
}
fn request(ui: &mut UiState, update: bool) -> Option<NetCommand> {
    if !allowed(ui) || ui.server_settings.pending.is_some() {
        return None;
    }
    if update && (!ui.server_settings.open || ui.server_settings.metadata.is_none()) {
        return None;
    }
    let name = ui.server_settings.name.trim().to_owned();
    let description = ui.server_settings.description.trim().to_owned();
    if update && !valid(&name, &description) {
        ui.server_settings.error = crate::ui::i18n::text(
            "Use a server name of 1–100 characters and a description of at most 2000 characters.",
        );
        return None;
    }
    let session_id = match &ui.conn {
        ConnState::Connected { session_id, .. } => session_id.clone(),
        _ => return None,
    };
    let id = uuid::Uuid::new_v4().to_string();
    ui.server_settings.pending = Some(Pending {
        id: id.clone(),
        started: Instant::now(),
        update,
    });
    ui.server_settings.error.clear();
    Some(NetCommand::ForSession {
        session_id,
        command: Box::new(NetCommand::NodeSettingsRequest(
            crate::proto::types::NodeSettingsRequest {
                request_id: id,
                update,
                display_name: if update { name } else { String::new() },
                description: if update { description } else { String::new() },
            },
        )),
    })
}
/// Open authorized node settings and retrieve current persisted metadata.
pub(in crate::ui) fn open(ui: &mut UiState) -> Option<NetCommand> {
    if !allowed(ui) {
        return None;
    }
    if !ui.server_settings.open {
        if let Some(metadata) = &ui.server_settings.metadata {
            ui.server_settings.name = metadata.name.clone();
            ui.server_settings.description = metadata.description.clone();
        } else if let ConnState::Connected { node_name, .. } = &ui.conn {
            ui.server_settings.name = node_name.clone();
        }
        ui.server_settings.open = true;
        ui.server_settings.dirty = false;
    }
    request(ui, false)
}
/// Register name/description editor actions; never persist an optimistic server name.
pub fn wire(window: &MainWindow, state: &Rc<RefCell<AppState>>) {
    for action in ["open", "reload", "save"] {
        let state = state.clone();
        let handler = move || {
            let (command, net) = {
                let mut state = state.borrow_mut();
                let command = if action == "open" {
                    open(&mut state.ui)
                } else {
                    request(&mut state.ui, action == "save")
                };
                (command, state.net.clone())
            };
            if let Some(command) = command {
                tokio::spawn(async move {
                    net.send(command).await;
                });
            }
        };
        match action {
            "open" => window
                .global::<crate::ui::slint::NavState>()
                .on_open_server_settings(handler),
            "reload" => window
                .global::<crate::ui::slint::NavState>()
                .on_server_settings_reload(handler),
            _ => window
                .global::<crate::ui::slint::NavState>()
                .on_server_settings_save(handler),
        }
    }
    {
        let state = state.clone();
        window
            .global::<crate::ui::slint::NavState>()
            .on_server_settings_close(move || {
                state.borrow_mut().ui.server_settings.open = false;
            });
    }
    for description in [false, true] {
        let state = state.clone();
        let handler = move |value: slint::SharedString| {
            let mut state = state.borrow_mut();
            if state.ui.server_settings.pending.is_none() {
                if description {
                    state.ui.server_settings.description = value.to_string();
                } else {
                    state.ui.server_settings.name = value.to_string();
                }
                state.ui.server_settings.dirty = true;
            }
        };
        if description {
            window
                .global::<crate::ui::slint::NavState>()
                .on_server_description_edited(handler)
        } else {
            window
                .global::<crate::ui::slint::NavState>()
                .on_server_name_edited(handler)
        }
    }
}
/// Apply public broadcasts, and match administrative responses by request ID.
pub fn receive(ui: &mut UiState, event: &NetEvent) {
    if matches!(
        event,
        NetEvent::Connected { .. }
            | NetEvent::Disconnected { .. }
            | NetEvent::Reconnecting { .. }
            | NetEvent::AccountRequired
    ) {
        ui.server_settings = Default::default();
        return;
    }
    let NetEvent::NodeSettingsResult { session_id, result } = event else {
        return;
    };
    if !matches!(&ui.conn,ConnState::Connected{session_id:current,..} if current==session_id) {
        return;
    }
    let matching = ui
        .server_settings
        .pending
        .as_ref()
        .is_some_and(|pending| pending.id == result.request_id);
    if result.error_code != 0 || !result.error.is_empty() {
        if matching {
            ui.server_settings.pending = None;
            ui.server_settings.error = result.error.chars().take(500).collect();
        }
        return;
    }
    if !valid(&result.display_name, &result.description) {
        if matching {
            ui.server_settings.pending = None;
            ui.server_settings.error =
                crate::ui::i18n::text("The server returned invalid settings.");
        }
        return;
    }
    let metadata = Metadata {
        name: result.display_name.clone(),
        description: result.description.clone(),
    };
    if let ConnState::Connected { node_name, .. } = &mut ui.conn {
        *node_name = metadata.name.clone();
    } else {
        return;
    }
    let saved = matching
        && ui
            .server_settings
            .pending
            .as_ref()
            .is_some_and(|pending| pending.update);
    if !ui.server_settings.dirty || saved {
        ui.server_settings.name = metadata.name.clone();
        ui.server_settings.description = metadata.description.clone();
    }
    if matching {
        ui.server_settings.pending = None;
        ui.server_settings.error.clear();
        if saved {
            ui.server_settings.dirty = false;
        }
    }
    ui.server_settings.metadata = Some(metadata);
}
/// Time out unconfirmed requests and hide settings when their authorization/scope disappears.
pub fn tick(ui: &mut UiState) {
    if !allowed(ui) {
        ui.server_settings.open = false;
        ui.server_settings.pending = None;
    }
    if ui
        .server_settings
        .pending
        .as_ref()
        .is_some_and(|pending| pending.started.elapsed() >= Duration::from_secs(10))
    {
        ui.server_settings.pending = None;
        ui.server_settings.error = crate::ui::i18n::text(
            "No confirmation received. Reload server settings before trying again.",
        );
    }
}
/// Synchronize the real editor and its loading/permission status with the native shell.
pub fn sync(window: &MainWindow, ui: &UiState) {
    let settings = &ui.server_settings;
    window
        .global::<crate::ui::slint::NavState>()
        .set_server_settings_open(settings.open && allowed(ui));
    window
        .global::<crate::ui::slint::NavState>()
        .set_server_name_draft(settings.name.as_str().into());
    window
        .global::<crate::ui::slint::NavState>()
        .set_server_description_draft(settings.description.as_str().into());
    window
        .global::<crate::ui::slint::NavState>()
        .set_server_settings_busy(settings.pending.is_some());
    window
        .global::<crate::ui::slint::NavState>()
        .set_server_settings_loaded(settings.metadata.is_some());
    window
        .global::<crate::ui::slint::NavState>()
        .set_server_settings_error(settings.error.as_str().into());
}

#[cfg(test)]
#[path = "../../../../tests/unit/ui/server_settings/tests.rs"]
mod tests;
