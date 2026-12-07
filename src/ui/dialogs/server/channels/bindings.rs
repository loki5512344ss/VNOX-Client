//! Node-advertised global channel management. Gateway authorization remains authoritative.
use crate::AppState;
use crate::ui::slint::MainWindow;
use slint::ComponentHandle;
use std::{cell::RefCell, rc::Rc};

use super::menu::{create_in, current_session, open_menu};
use super::{AdminState, Dialog, open, prepare_for_session};
/// Connect transient management callbacks; every submission rechecks server capability and scope.
pub fn wire(window: &MainWindow, state: &Rc<RefCell<AppState>>) {
    crate::ui::dialogs::server::settings::wire(window, state);
    wire_menus(window, state);
    for operation in ["create", "rename", "delete"] {
        let state = state.clone();
        let handler = move |value: slint::SharedString| {
            open(&mut state.borrow_mut().ui, operation, value.as_str())
        };
        match operation {
            "create" => window
                .global::<crate::ui::slint::NavState>()
                .on_create_global_channel(handler),
            "rename" => window
                .global::<crate::ui::slint::NavState>()
                .on_rename_global_channel(handler),
            _ => window
                .global::<crate::ui::slint::NavState>()
                .on_delete_global_channel(handler),
        }
    }
    {
        let state = state.clone();
        window
            .global::<crate::ui::slint::NavState>()
            .on_channel_admin_name_edited(move |name| {
                let mut state = state.borrow_mut();
                if state.ui.channel_admin.pending.is_some() {
                    return;
                }
                if let Some(
                    Dialog::Create { name: value, .. } | Dialog::Rename { name: value, .. },
                ) = state.ui.channel_admin.dialog.as_mut()
                {
                    *value = name.to_string();
                }
            });
    }
    {
        let state = state.clone();
        window
            .global::<crate::ui::slint::NavState>()
            .on_channel_admin_cancel(move || {
                // Cancellation closes the UI; it cannot recall a request already sent to the server.
                state.borrow_mut().ui.channel_admin = AdminState::default();
            });
    }
    {
        let state = state.clone();
        window
            .global::<crate::ui::slint::NavState>()
            .on_channel_admin_submit(move || {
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

fn wire_menus(window: &MainWindow, state: &Rc<RefCell<AppState>>) {
    {
        let state = state.clone();
        window
            .global::<crate::ui::slint::NavState>()
            .on_open_node_menu(move |x, y| open_menu(&mut state.borrow_mut().ui, true, "", x, y));
    }
    {
        let state = state.clone();
        window
            .global::<crate::ui::slint::NavState>()
            .on_open_channel_menu(move |id, x, y| {
                open_menu(&mut state.borrow_mut().ui, false, id.as_str(), x, y)
            });
    }
    {
        let state = state.clone();
        window
            .global::<crate::ui::slint::NavState>()
            .on_management_menu_close(move || {
                state.borrow_mut().ui.channel_admin.menu = None;
            });
    }
    {
        let state = state.clone();
        window
            .global::<crate::ui::slint::NavState>()
            .on_toggle_category(move |id| {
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
        window
            .global::<crate::ui::slint::NavState>()
            .on_channel_admin_parent_selected(move |index| {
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
        let clipboard = std::cell::RefCell::new(arboard::Clipboard::new().ok());
        window
            .global::<crate::ui::slint::NavState>()
            .on_management_menu_chosen(move |action| {
                let (command, net) = {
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
                    match action.as_str() {
                        "integrations" => {
                            let Some(channel) = state.ui.channels.iter().find(|channel| {
                                channel.id == menu.context
                                    && channel.kind == "text"
                                    && channel.guild_id.as_ref().is_some_and(|id| !id.is_empty())
                                    && channel.guild_id == state.ui.active_guild_id
                            }) else {
                                return;
                            };
                            let scope = vnox_client::net::features::webhooks::Scope {
                                connection: state.connection_generation,
                                channel_id: channel.id.clone(),
                                channel_name: channel.name.clone(),
                                guild_id: channel.guild_id.clone().unwrap_or_default(),
                            };
                            if let Some(window) = weak.upgrade()
                                && let Some(webhooks) = &state.webhooks
                                && let Err(error) = webhooks.open(&window, scope, true)
                            {
                                tracing::warn!(%error, "Cannot open channel integrations");
                            }
                        }
                        "settings" => {
                            command = crate::ui::dialogs::server::settings::open(&mut state.ui)
                        }
                        "copy-address" => {
                            let address = state
                                .ui
                                .olm_scope
                                .as_ref()
                                .map(|scope| scope.0.as_str())
                                .unwrap_or(&state.ui.connect_input);
                            let mut owner = clipboard.borrow_mut();
                            if owner.is_none() {
                                *owner = arboard::Clipboard::new().ok();
                            }
                            match owner
                                .as_mut()
                                .map(|clipboard| clipboard.set_text(address.to_owned()))
                            {
                                Some(Ok(())) => {
                                    if let Some(window) = weak.upgrade() {
                                        window
                                            .global::<crate::ui::slint::SessionState>()
                                            .set_toast_text(crate::ui::i18n::text("Copied").into());
                                    }
                                }
                                Some(Err(error)) => {
                                    tracing::warn!(%error, "could not copy node address")
                                }
                                None => tracing::warn!("clipboard is unavailable"),
                            }
                        }
                        "rename" | "delete" => open(&mut state.ui, action.as_str(), &menu.context),
                        kind => create_in(&mut state.ui, kind, &menu.context),
                    }
                    (command, state.net.clone())
                };
                if let Some(command) = command {
                    tokio::spawn(async move {
                        net.send(command).await;
                    });
                }
            });
    }
}
