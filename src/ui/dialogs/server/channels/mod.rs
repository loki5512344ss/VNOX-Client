//! Node-advertised global channel management. Gateway authorization remains authoritative.
use crate::proto::types::NetCommand;
use crate::proto::types::NetEvent;
use crate::ui::state::ConnState;
use crate::ui::state::UiState;
use std::time::{Duration, Instant};

mod bindings;
mod menu;
mod model;
pub use bindings::wire;
use menu::{Menu, category_choices, current_session};
pub use model::{sidebar_channels, sync};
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

pub(in crate::ui) fn allowed(ui: &UiState) -> bool {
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
        ui.channel_admin.error =
            crate::ui::i18n::text("This global channel is no longer available.");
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
            crate::ui::i18n::text("This channel type or category is no longer available.");
        return None;
    }
    let name = dialog.name().trim();
    if !matches!(dialog, Dialog::Delete { .. })
        && (name.is_empty() || name.chars().count() > 100 || name.chars().any(char::is_control))
    {
        ui.channel_admin.error = crate::ui::i18n::text(
            "Enter a channel name (1–100 characters, no control characters).",
        );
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
        ui.channel_admin.error = crate::ui::i18n::text(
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
            crate::ui::i18n::format("Server error: {message}", &[("message", message.clone())]);
    }
}

#[cfg(test)]
#[path = "../../../../../tests/unit/ui/channel_admin/tests/mod.rs"]
mod tests;
