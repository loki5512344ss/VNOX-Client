//! Node-advertised global channel management. Gateway authorization remains authoritative.
use crate::{
    AppState,
    net::{NetCommand, NetEvent},
    ui::{
        slint::MainWindow,
        state::{ConnState, UiState},
    },
};
use slint::{ComponentHandle, Model};
use std::{
    cell::RefCell,
    rc::Rc,
    time::{Duration, Instant},
};

#[derive(Clone)]
enum Dialog {
    Create {
        parent_id: Option<String>,
        id: String,
        name: String,
        kind: String,
    },
    Rename {
        id: String,
        name: String,
    },
    Delete {
        id: String,
        name: String,
    },
}
impl Dialog {
    fn id(&self) -> &str {
        match self {
            Self::Create { id, .. } | Self::Rename { id, .. } | Self::Delete { id, .. } => id,
        }
    }
    fn name(&self) -> &str {
        match self {
            Self::Create { name, .. } | Self::Rename { name, .. } | Self::Delete { name, .. } => {
                name
            }
        }
    }
    fn operation(&self) -> &str {
        match self {
            Self::Create { .. } => "create",
            Self::Rename { .. } => "rename",
            Self::Delete { .. } => "delete",
        }
    }
}
/// Unsaved dialog draft and at most one unacknowledged global channel operation.
#[derive(Default)]
pub struct AdminState {
    menu: Option<Menu>,
    categories: Vec<(String, String)>,
    dialog: Option<Dialog>,
    pending: Option<Instant>,
    error: String,
}

pub(super) fn allowed(ui: &UiState) -> bool {
    ui.node_admin
        && matches!(ui.conn, ConnState::Connected { .. })
        && !ui.connection.authentication_required
        && ui.central_account.is_some()
        && ui.active_guild_id.is_none()
        && !ui.browsing_dms
}
fn open(ui: &mut UiState, operation: &str, id_or_kind: &str) {
    if !allowed(ui) || ui.channel_admin.pending.is_some() {
        return;
    }
    let dialog = if operation == "create" {
        if !["text", "voice", "category", "forum"].contains(&id_or_kind)
            || (id_or_kind == "category" && !ui.channel_structure_supported)
            || (id_or_kind == "forum" && !ui.forum.supported)
        {
            return;
        }
        Dialog::Create {
            parent_id: None,
            id: uuid::Uuid::new_v4().to_string(),
            name: String::new(),
            kind: id_or_kind.to_owned(),
        }
    } else {
        let Some(channel) = ui
            .channels
            .iter()
            .find(|channel| channel.id == id_or_kind && channel.guild_id.is_none())
        else {
            return;
        };
        match operation {
            "rename" => Dialog::Rename {
                id: channel.id.clone(),
                name: channel.name.clone(),
            },
            "delete" => Dialog::Delete {
                id: channel.id.clone(),
                name: channel.name.clone(),
            },
            _ => return,
        }
    };
    let categories = category_choices(ui);
    ui.channel_admin = AdminState {
        categories,
        dialog: Some(dialog),
        ..Default::default()
    };
}
fn prepare(ui: &mut UiState) -> Option<NetCommand> {
    if !allowed(ui) || ui.channel_admin.pending.is_some() {
        return None;
    }
    let dialog = ui.channel_admin.dialog.clone()?;
    if !matches!(dialog, Dialog::Create { .. })
        && !ui
            .channels
            .iter()
            .any(|channel| channel.id == dialog.id() && channel.guild_id.is_none())
    {
        ui.channel_admin.error = super::i18n::text("This global channel is no longer available.");
        return None;
    }
    if let Dialog::Create {
        kind, parent_id, ..
    } = &dialog
        && ((kind == "category" && !ui.channel_structure_supported)
            || (kind == "forum" && !ui.forum.supported)
            || parent_id.as_ref().is_some_and(|parent| {
                !ui.channels.iter().any(|channel| {
                    channel.id == *parent
                        && channel.kind == "category"
                        && channel.guild_id.is_none()
                })
            }))
    {
        ui.channel_admin.error =
            super::i18n::text("This channel type or category is no longer available.");
        return None;
    }
    let name = dialog.name().trim();
    if !matches!(dialog, Dialog::Delete { .. })
        && (name.is_empty() || name.chars().count() > 100 || name.chars().any(char::is_control))
    {
        ui.channel_admin.error =
            super::i18n::text("Enter a channel name (1–100 characters, no control characters).");
        return None;
    }
    let command = match dialog {
        Dialog::Create {
            ref id,
            ref kind,
            ref parent_id,
            ..
        } => NetCommand::ChannelCreate {
            channel_id: id.clone(),
            channel_name: name.to_owned(),
            kind: kind.clone(),
            guild_id: None,
            parent_id: parent_id.clone(),
            position: 0,
        },
        Dialog::Rename { ref id, .. } => NetCommand::ChannelEdit {
            channel_id: id.clone(),
            channel_name: name.to_owned(),
            parent_id: None,
            position: None,
        },
        Dialog::Delete { ref id, .. } => NetCommand::ChannelDelete {
            channel_id: id.clone(),
        },
    };
    ui.channel_admin.pending = Some(Instant::now());
    ui.channel_admin.error.clear();
    Some(command)
}

fn prepare_for_session(ui: &mut UiState) -> Option<NetCommand> {
    let session_id = match &ui.conn {
        ConnState::Connected { session_id, .. } => session_id.clone(),
        _ => return None,
    };
    let command = prepare(ui)?;
    Some(NetCommand::ForSession {
        session_id,
        command: Box::new(command),
    })
}

/// Connect transient management callbacks; every submission rechecks server capability and scope.
pub fn wire(window: &MainWindow, state: &Rc<RefCell<AppState>>) {
    super::server_settings::wire(window, state);
    wire_menus(window, state);
    for operation in ["create", "rename", "delete"] {
        let state = state.clone();
        let handler = move |value: slint::SharedString| {
            open(&mut state.borrow_mut().ui, operation, value.as_str())
        };
        match operation {
            "create" => window.on_create_global_channel(handler),
            "rename" => window.on_rename_global_channel(handler),
            _ => window.on_delete_global_channel(handler),
        }
    }
    {
        let state = state.clone();
        window.on_channel_admin_name_edited(move |name| {
            let mut state = state.borrow_mut();
            if state.ui.channel_admin.pending.is_some() {
                return;
            }
            if let Some(Dialog::Create { name: value, .. } | Dialog::Rename { name: value, .. }) =
                state.ui.channel_admin.dialog.as_mut()
            {
                *value = name.to_string();
            }
        });
    }
    {
        let state = state.clone();
        window.on_channel_admin_cancel(move || {
            // Cancellation closes the UI; it cannot recall a request already sent to the server.
            state.borrow_mut().ui.channel_admin = AdminState::default();
        });
    }
    {
        let state = state.clone();
        window.on_channel_admin_submit(move || {
            let (command, net) = {
                let mut state = state.borrow_mut();
                (prepare_for_session(&mut state.ui), state.net.clone())
            };
            if let Some(command) = command {
                tokio::spawn(async move {
                    net.send(command).await;
                });
            }
        });
    }
}

/// Close unavailable management UI and report an unacknowledged request after ten seconds.
pub fn tick(ui: &mut UiState) {
    if ui
        .channel_admin
        .menu
        .as_ref()
        .is_some_and(|menu| current_session(ui) != Some(menu.session_id.as_str()))
    {
        ui.channel_admin.menu = None;
    }
    if !allowed(ui) {
        ui.channel_admin.dialog = None;
        ui.channel_admin.pending = None;
        return;
    }
    if ui
        .channel_admin
        .pending
        .is_some_and(|started| started.elapsed() >= Duration::from_secs(10))
    {
        ui.channel_admin.pending = None;
        ui.channel_admin.error = super::i18n::text(
            "No confirmation received. Close this dialog and check the channel list before trying again.",
        );
    }
}
/// Consume matching server acknowledgements without changing channel membership optimistically.
pub fn receive(ui: &mut UiState, event: &NetEvent) {
    if matches!(
        event,
        NetEvent::Disconnected { .. } | NetEvent::Reconnecting { .. } | NetEvent::AccountRequired
    ) {
        ui.node_admin = false;
        ui.channel_admin = AdminState::default();
        return;
    }
    if ui.channel_admin.pending.is_none() {
        return;
    }
    let Some(dialog) = &ui.channel_admin.dialog else {
        return;
    };
    let success = match (dialog, event) {
        (
            Dialog::Create { id, name, .. },
            NetEvent::ChannelCreated {
                channel_id,
                channel_name,
                guild_id,
                ..
            }
            | NetEvent::ChannelState {
                channel_id,
                channel_name,
                guild_id,
                ..
            },
        ) => id == channel_id && name.trim() == channel_name && guild_id.is_none(),
        (
            Dialog::Rename { id, name },
            NetEvent::ChannelEdited {
                channel_id,
                channel_name,
                ..
            },
        ) => id == channel_id && name.trim() == channel_name,
        (Dialog::Delete { id, .. }, NetEvent::ChannelDeleted { channel_id }) => id == channel_id,
        _ => false,
    };
    if success {
        ui.channel_admin = AdminState::default();
    } else if let NetEvent::Error { message, .. } = event {
        // LNEx generic errors do not carry a request ID. Keep the dialog and its draft;
        // never infer success or roll back a server change from an uncorrelated error.
        ui.channel_admin.pending = None;
        ui.channel_admin.error =
            super::i18n::format("Server error: {message}", &[("message", message.clone())]);
    }
}
/// Copy the capability and transient management state into the native UI.
pub fn sync(window: &MainWindow, ui: &UiState) {
    super::server_settings::sync(window, ui);
    let menu = ui.channel_admin.menu.as_ref();
    window.set_management_menu_open(menu.is_some());
    window.set_management_menu_x(menu.map(|menu| menu.x).unwrap_or(0.0));
    window.set_management_menu_y(menu.map(|menu| menu.y).unwrap_or(0.0));
    let actions = menu
        .map(|menu| {
            menu.actions
                .iter()
                .map(|item| crate::ui::slint::ManagementAction {
                    text: item.text.clone().into(),
                    icon: item.icon.into(),
                    action: item.action.into(),
                    danger: item.action == "delete" || item.action == "disconnect",
                })
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    if !window
        .get_management_actions()
        .iter()
        .eq(actions.iter().cloned())
    {
        window.set_management_actions(std::rc::Rc::new(slint::VecModel::from(actions)).into());
    }
    let mut names = vec![slint::SharedString::from(super::i18n::text("No category"))];
    names.extend(
        ui.channel_admin
            .categories
            .iter()
            .map(|(_, name)| name.as_str().into()),
    );
    if !window
        .get_channel_admin_parent_names()
        .iter()
        .eq(names.iter().cloned())
    {
        window
            .set_channel_admin_parent_names(std::rc::Rc::new(slint::VecModel::from(names)).into());
    }
    let parent = match &ui.channel_admin.dialog {
        Some(Dialog::Create { parent_id, .. }) => parent_id.as_deref(),
        _ => None,
    };
    window.set_channel_admin_parent_index(
        parent
            .and_then(|id| {
                ui.channel_admin
                    .categories
                    .iter()
                    .position(|(value, _)| value == id)
            })
            .map(|index| index + 1)
            .unwrap_or(0) as i32,
    );
    window.set_node_structure(ui.channel_structure_supported);
    window.set_node_forums(ui.forum.supported);

    window.set_node_admin(allowed(ui));
    let dialog = ui.channel_admin.dialog.as_ref();
    window.set_channel_admin_open(dialog.is_some() && allowed(ui));
    window.set_channel_admin_operation(dialog.map(Dialog::operation).unwrap_or("").into());
    window.set_channel_admin_name(dialog.map(Dialog::name).unwrap_or("").into());
    window.set_channel_admin_kind(
        match dialog {
            Some(Dialog::Create { kind, .. }) => kind.as_str(),
            _ => "",
        }
        .into(),
    );
    window.set_channel_admin_busy(ui.channel_admin.pending.is_some());
    window.set_channel_admin_error(ui.channel_admin.error.as_str().into());
}

struct MenuAction {
    text: String,
    icon: &'static str,
    action: &'static str,
}
struct Menu {
    session_id: String,
    context: String,
    x: f32,
    y: f32,
    actions: Vec<MenuAction>,
}
fn current_session(ui: &UiState) -> Option<&str> {
    match &ui.conn {
        ConnState::Connected { session_id, .. } => Some(session_id),
        _ => None,
    }
}
fn category_choices(ui: &UiState) -> Vec<(String, String)> {
    let mut categories: Vec<_> = ui
        .channels
        .iter()
        .filter(|channel| channel.kind == "category" && channel.guild_id.is_none())
        .collect();
    categories.sort_by_key(|channel| (channel.position, channel.name.clone(), channel.id.clone()));
    categories
        .into_iter()
        .map(|channel| (channel.id.clone(), channel.name.clone()))
        .collect()
}
fn create_in(ui: &mut UiState, kind: &str, context: &str) {
    let parent = ui
        .channels
        .iter()
        .find(|channel| channel.id == context && channel.guild_id.is_none())
        .and_then(|channel| {
            if channel.kind == "category" {
                Some(channel.id.clone())
            } else {
                channel.parent_id.clone()
            }
        });
    open(ui, "create", kind);
    if kind != "category"
        && let Some(Dialog::Create { parent_id, .. }) = &mut ui.channel_admin.dialog
    {
        *parent_id = parent;
    }
}
fn open_menu(ui: &mut UiState, server: bool, context: &str, x: f32, y: f32) {
    let Some(session_id) = current_session(ui).map(str::to_owned) else {
        return;
    };
    if ui.active_guild_id.is_some()
        || ui.browsing_dms
        || ui.central_account.is_none()
        || (!server && !allowed(ui))
    {
        return;
    }
    let mut actions = Vec::new();
    let mut add = |text: &str, icon, action| {
        actions.push(MenuAction {
            text: super::i18n::text(text),
            icon,
            action,
        })
    };
    if server {
        if allowed(ui) && ui.node_settings_supported {
            add("Server settings", "settings", "settings");
        }
        add("Disconnect from server", "log-out", "disconnect");
    } else {
        add("Create text channel", "hash", "text");
        add("Create voice room", "volume-2", "voice");
        if ui.channel_structure_supported {
            add("Create category", "folder", "category");
        }
        if ui.forum.supported {
            add("Create forum", "messages-square", "forum");
        }
        if ui
            .channels
            .iter()
            .any(|channel| channel.id == context && channel.guild_id.is_none())
        {
            add("Rename channel", "pencil", "rename");
            add("Delete channel", "trash-2", "delete");
        }
    }
    ui.channel_admin.menu = Some(Menu {
        session_id,
        context: context.to_owned(),
        x,
        y,
        actions,
    });
}
fn wire_menus(window: &MainWindow, state: &Rc<RefCell<AppState>>) {
    {
        let state = state.clone();
        window.on_open_node_menu(move |x, y| open_menu(&mut state.borrow_mut().ui, true, "", x, y));
    }
    {
        let state = state.clone();
        window.on_open_channel_menu(move |id, x, y| {
            open_menu(&mut state.borrow_mut().ui, false, id.as_str(), x, y)
        });
    }
    {
        let state = state.clone();
        window.on_management_menu_close(move || {
            state.borrow_mut().ui.channel_admin.menu = None;
        });
    }
    {
        let state = state.clone();
        window.on_toggle_category(move |id| {
            let mut state = state.borrow_mut();
            if state
                .ui
                .channels
                .iter()
                .any(|channel| channel.id == id.as_str() && channel.kind == "category")
                && !state.ui.collapsed_categories.remove(id.as_str())
            {
                state.ui.collapsed_categories.insert(id.to_string());
            }
        });
    }
    {
        let state = state.clone();
        window.on_channel_admin_parent_selected(move |index| {
            let mut state = state.borrow_mut();
            if state.ui.channel_admin.pending.is_some() {
                return;
            }
            let parent = if index == 0 {
                None
            } else {
                state
                    .ui
                    .channel_admin
                    .categories
                    .get(index.saturating_sub(1) as usize)
                    .map(|(id, _)| id.clone())
            };
            if let Some(Dialog::Create {
                parent_id, kind, ..
            }) = &mut state.ui.channel_admin.dialog
                && kind != "category"
            {
                *parent_id = parent;
            }
        });
    }
    {
        let state = state.clone();
        let weak = window.as_weak();
        window.on_management_menu_chosen(move |action| {
            let (command, net, disconnect) = {
                let mut state = state.borrow_mut();
                let Some(menu) = state.ui.channel_admin.menu.take() else {
                    return;
                };
                if current_session(&state.ui) != Some(menu.session_id.as_str())
                    || !menu
                        .actions
                        .iter()
                        .any(|item| item.action == action.as_str())
                {
                    return;
                }
                let mut command = None;
                let mut disconnect = false;
                match action.as_str() {
                    "settings" => command = super::server_settings::open(&mut state.ui),
                    "disconnect" => disconnect = true,
                    "rename" | "delete" => open(&mut state.ui, action.as_str(), &menu.context),
                    kind => create_in(&mut state.ui, kind, &menu.context),
                }
                (command, state.net.clone(), disconnect)
            };
            if let Some(command) = command {
                tokio::spawn(async move {
                    net.send(command).await;
                });
            }
            if disconnect && let Some(window) = weak.upgrade() {
                window.invoke_disconnect();
            }
        });
    }
}

/// Flatten one-level categories without turning containers into channel subscriptions.
pub fn sidebar_channels(ui: &UiState) -> Vec<crate::ui::slint::ChannelItem> {
    let mut visible: Vec<_> = ui
        .channels
        .iter()
        .filter(|channel| match ui.active_guild_id.as_deref() {
            None => channel.guild_id.is_none(),
            Some(id) => channel.guild_id.is_none() || channel.guild_id.as_deref() == Some(id),
        })
        .collect();
    visible.sort_by_key(|channel| (channel.position, channel.name.clone(), channel.id.clone()));
    let categories: Vec<_> = visible
        .iter()
        .copied()
        .filter(|channel| channel.kind == "category")
        .collect();
    let mut result = Vec::new();
    let mut push = |channel: &crate::ui::state::Channel, indent| {
        result.push(crate::ui::slint::ChannelItem {
            channel_id: channel.id.as_str().into(),
            name: channel.name.as_str().into(),
            kind: channel.kind.as_str().into(),
            is_global: channel.guild_id.is_none(),
            indented: indent,
            collapsed: ui.collapsed_categories.contains(&channel.id),
            parent_id: channel.parent_id.as_deref().unwrap_or("").into(),
        })
    };
    for channel in &visible {
        if channel.kind != "category"
            && (channel.parent_id.is_none()
                || !categories
                    .iter()
                    .any(|parent| Some(parent.id.as_str()) == channel.parent_id.as_deref()))
        {
            push(channel, false);
        }
    }
    for category in categories {
        push(category, false);
        if !ui.collapsed_categories.contains(&category.id) {
            for channel in &visible {
                if channel.parent_id.as_deref() == Some(category.id.as_str()) {
                    push(channel, true);
                }
            }
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    fn admin() -> UiState {
        UiState {
            node_admin: true,
            conn: ConnState::Connected {
                session_id: "fixture".into(),
                node_name: "Fixture server".into(),
            },
            central_account: Some(crate::net::account::AccountSummary {
                user_id: "fixture-account".into(),
                handle: "fixture".into(),
                display_name: "Fixture".into(),
                avatar_url: None,
                profile_complete: false,
            }),
            channels: vec![
                crate::ui::state::Channel {
                    id: "global".into(),
                    name: "General".into(),
                    kind: "text".into(),
                    guild_id: None,
                    parent_id: None,
                    position: 0,
                    members: vec![],
                },
                crate::ui::state::Channel {
                    id: "guild-channel".into(),
                    name: "Guild".into(),
                    kind: "voice".into(),
                    guild_id: Some("guild".into()),
                    parent_id: None,
                    position: 0,
                    members: vec![],
                },
            ],
            ..Default::default()
        }
    }
    #[test]
    fn every_management_command_is_scoped_to_the_session_that_prepared_it() {
        for (operation, value) in [
            ("create", "text"),
            ("rename", "global"),
            ("delete", "global"),
        ] {
            let mut ui = admin();
            open(&mut ui, operation, value);
            if let Some(Dialog::Create { name, .. }) = &mut ui.channel_admin.dialog {
                *name = "New".into();
            }
            let command = prepare_for_session(&mut ui).unwrap();
            ui.conn = ConnState::Connected {
                session_id: "replacement-session".into(),
                node_name: "Other node".into(),
            };
            match command {
                NetCommand::ForSession {
                    session_id,
                    command,
                } => {
                    assert_eq!(session_id, "fixture");
                    assert!(matches!(
                        *command,
                        NetCommand::ChannelCreate { .. }
                            | NetCommand::ChannelEdit { .. }
                            | NetCommand::ChannelDelete { .. }
                    ));
                }
                _ => panic!("management command escaped its original session"),
            }
        }
    }
    #[test]
    fn capability_and_global_scope_are_rechecked_for_every_action() {
        let mut ui = admin();
        ui.node_admin = false;
        open(&mut ui, "create", "text");
        assert!(ui.channel_admin.dialog.is_none());
        ui.node_admin = true;
        open(&mut ui, "rename", "guild-channel");
        assert!(ui.channel_admin.dialog.is_none());
        ui.active_guild_id = Some("guild".into());
        open(&mut ui, "create", "text");
        assert!(ui.channel_admin.dialog.is_none());
        ui.active_guild_id = None;
        open(&mut ui, "create", "text");
        ui.node_admin = false;
        assert!(prepare(&mut ui).is_none());
        tick(&mut ui);
        assert!(ui.channel_admin.dialog.is_none());
    }
    #[test]
    fn create_keeps_stable_id_and_draft_until_matching_server_confirmation() {
        let mut ui = admin();
        open(&mut ui, "create", "voice");
        if let Some(Dialog::Create { name, .. }) = &mut ui.channel_admin.dialog {
            *name = "  New room  ".into();
        }
        let before = ui.channels.len();
        let id = match prepare(&mut ui).unwrap() {
            NetCommand::ChannelCreate {
                channel_id,
                channel_name,
                kind,
                guild_id,
                ..
            } => {
                assert_eq!(channel_name, "New room");
                assert_eq!(kind, "voice");
                assert!(guild_id.is_none());
                channel_id
            }
            _ => panic!(),
        };
        assert_eq!(ui.channels.len(), before);
        assert!(prepare(&mut ui).is_none());
        receive(
            &mut ui,
            &NetEvent::ChannelCreated {
                channel_id: "unrelated".into(),
                channel_name: "Other".into(),
                kind: "voice".into(),
                guild_id: None,
                parent_id: None,
                position: 0,
            },
        );
        assert!(ui.channel_admin.pending.is_some());
        receive(
            &mut ui,
            &NetEvent::Error {
                code: 1,
                message: "permission denied".into(),
            },
        );
        assert!(ui.channel_admin.pending.is_none());
        assert!(!ui.channel_admin.error.is_empty());
        assert_eq!(ui.channel_admin.dialog.as_ref().unwrap().id(), id);
        assert!(prepare(&mut ui).is_some());
        receive(
            &mut ui,
            &NetEvent::ChannelState {
                channel_id: id,
                channel_name: "New room".into(),
                kind: "voice".into(),
                guild_id: None,
                parent_id: None,
                position: 0,
                members: vec![],
                voice_endpoint: String::new(),
            },
        );
        assert!(ui.channel_admin.dialog.is_none());
    }
    #[test]
    fn rename_and_delete_require_submit_and_matching_ack_and_handle_disconnect() {
        let mut ui = admin();
        open(&mut ui, "rename", "global");
        if let Some(Dialog::Rename { name, .. }) = &mut ui.channel_admin.dialog {
            *name = "Renamed".into();
        }
        assert!(
            matches!(prepare(&mut ui),Some(NetCommand::ChannelEdit{channel_name,..}) if channel_name=="Renamed")
        );
        receive(
            &mut ui,
            &NetEvent::ChannelEdited {
                channel_id: "global".into(),
                channel_name: "Renamed".into(),
                parent_id: None,
                position: None,
            },
        );
        assert!(ui.channel_admin.dialog.is_none());
        open(&mut ui, "delete", "global");
        assert!(ui.channel_admin.pending.is_none());
        assert_eq!(ui.channels.len(), 2);
        assert!(
            matches!(prepare(&mut ui),Some(NetCommand::ChannelDelete{channel_id}) if channel_id=="global")
        );
        receive(
            &mut ui,
            &NetEvent::Disconnected {
                reason: "fixture".into(),
                will_retry: false,
            },
        );
        assert!(!ui.node_admin);
        assert!(ui.channel_admin.dialog.is_none());
    }
    #[test]
    fn invalid_names_and_timeout_do_not_mutate_channels_or_duplicate_requests() {
        let mut ui = admin();
        open(&mut ui, "create", "text");
        assert!(prepare(&mut ui).is_none());
        if let Some(Dialog::Create { name, .. }) = &mut ui.channel_admin.dialog {
            *name = "bad\nname".into();
        }
        assert!(prepare(&mut ui).is_none());
        if let Some(Dialog::Create { name, .. }) = &mut ui.channel_admin.dialog {
            *name = "Valid".into();
        }
        assert!(prepare(&mut ui).is_some());
        ui.channel_admin.pending = Some(Instant::now() - Duration::from_secs(11));
        tick(&mut ui);
        assert!(ui.channel_admin.pending.is_none());
        assert!(!ui.channel_admin.error.is_empty());
        assert_eq!(ui.channels.len(), 2);
    }

    fn titles(ui: &UiState) -> Vec<&'static str> {
        ui.channel_admin
            .menu
            .as_ref()
            .map(|menu| menu.actions.iter().map(|a| a.action).collect())
            .unwrap_or_default()
    }
    #[test]
    fn old_gateways_never_get_category_or_forum_dialogs_or_packets() {
        let mut ui = admin();
        for kind in ["category", "forum"] {
            open(&mut ui, "create", kind);
            assert!(
                ui.channel_admin.dialog.is_none(),
                "{kind} needs a capability"
            );
        }
        ui.channel_structure_supported = true;
        open(&mut ui, "create", "category");
        assert!(ui.channel_admin.dialog.is_some());
        if let Some(Dialog::Create { name, .. }) = &mut ui.channel_admin.dialog {
            *name = "Cat".into();
        }
        ui.channel_structure_supported = false;
        assert!(
            prepare(&mut ui).is_none(),
            "capability is rechecked on submit"
        );
    }
    #[test]
    fn non_admin_cannot_open_menus_or_dialogs() {
        let mut ui = admin();
        ui.node_admin = false;
        open(&mut ui, "create", "text");
        assert!(ui.channel_admin.dialog.is_none());
        open_menu(&mut ui, false, "", 1.0, 1.0);
        assert!(ui.channel_admin.menu.is_none());
        assert!(prepare(&mut ui).is_none());
    }
    #[test]
    fn create_inside_category_carries_parent_and_stale_session_menu_is_dropped() {
        let mut ui = admin();
        ui.channel_structure_supported = true;
        ui.channels.push(crate::ui::state::Channel {
            id: "cat".into(),
            name: "Category".into(),
            kind: "category".into(),
            guild_id: None,
            parent_id: None,
            position: 0,
            members: vec![],
        });
        open_menu(&mut ui, false, "cat", 1.0, 1.0);
        let actions = titles(&ui);
        assert!(actions.contains(&"text") && actions.contains(&"voice"));
        create_in(&mut ui, "text", "cat");
        if let Some(Dialog::Create { name, .. }) = &mut ui.channel_admin.dialog {
            *name = "Inside".into();
        }
        let command = Box::new(prepare(&mut ui).unwrap());
        assert!(
            matches!(*command, NetCommand::ChannelCreate { parent_id: Some(ref p), .. } if p == "cat")
        );
        open_menu(&mut ui, false, "cat", 1.0, 1.0);
        ui.conn = ConnState::Connected {
            session_id: "other".into(),
            node_name: "x".into(),
        };
        tick(&mut ui);
        assert!(ui.channel_admin.menu.is_none());
    }
}
