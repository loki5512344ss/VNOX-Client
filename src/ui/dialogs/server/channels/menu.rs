//! Node-advertised global channel management. Gateway authorization remains authoritative.
use crate::ui::state::ConnState;
use crate::ui::state::UiState;

use super::{Dialog, allowed, open};
pub(super) struct MenuAction {
    pub(super) text: String,
    pub(super) icon: &'static str,
    pub(super) action: &'static str,
}

pub(super) struct Menu {
    pub(super) session_id: String,
    pub(super) context: String,
    pub(super) x: f32,
    pub(super) y: f32,
    pub(super) actions: Vec<MenuAction>,
}

pub(in crate::ui) fn current_session(ui: &UiState) -> Option<&str> {
    match &ui.conn {
        ConnState::Connected { session_id, .. } => Some(session_id),
        _ => None,
    }
}

pub(in crate::ui) fn category_choices(ui: &UiState) -> Vec<(String, String)> {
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

pub(in crate::ui) fn create_in(ui: &mut UiState, kind: &str, context: &str) {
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

pub(in crate::ui) fn open_menu(ui: &mut UiState, server: bool, context: &str, x: f32, y: f32) {
    let Some(session_id) = current_session(ui).map(str::to_owned) else {
        return;
    };
    if ui.browsing_dms || ui.central_account.is_none() {
        return;
    }
    let mut actions = Vec::new();
    let mut add = |text: &str, icon, action| {
        actions.push(MenuAction {
            text: crate::ui::i18n::text(text),
            icon,
            action,
        })
    };
    if server {
        if allowed(ui) && ui.node_settings_supported {
            add("Server settings", "settings", "settings");
        }
        add("Copy node address", "clipboard", "copy-address");
    } else if allowed(ui) && ui.active_guild_id.is_none() {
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
    if !server
        && ui.channels.iter().any(|channel| {
            channel.id == context
                && channel.kind == "text"
                && channel.guild_id.as_ref().is_some_and(|id| !id.is_empty())
                && channel.guild_id == ui.active_guild_id
        })
    {
        add("Integrations", "webhook", "integrations");
    }
    if actions.is_empty() {
        return;
    }
    ui.channel_admin.menu = Some(Menu {
        session_id,
        context: context.to_owned(),
        x,
        y,
        actions,
    });
}
