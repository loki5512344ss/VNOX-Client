//! Node-advertised global channel management. Gateway authorization remains authoritative.
use crate::ui::slint::MainWindow;
use crate::ui::state::UiState;
use slint::{ComponentHandle, Model};

use super::{Dialog, allowed};
/// Copy the capability and transient management state into the native UI.
pub fn sync(window: &MainWindow, ui: &UiState) {
    crate::ui::dialogs::server::settings::sync(window, ui);
    let menu = ui.channel_admin.menu.as_ref();
    window
        .global::<crate::ui::slint::NavState>()
        .set_management_menu_open(menu.is_some());
    window
        .global::<crate::ui::slint::NavState>()
        .set_management_menu_x(menu.map(|menu| menu.x).unwrap_or(0.0));
    window
        .global::<crate::ui::slint::NavState>()
        .set_management_menu_y(menu.map(|menu| menu.y).unwrap_or(0.0));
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
        .global::<crate::ui::slint::NavState>()
        .get_management_actions()
        .iter()
        .eq(actions.iter().cloned())
    {
        window
            .global::<crate::ui::slint::NavState>()
            .set_management_actions(std::rc::Rc::new(slint::VecModel::from(actions)).into());
    }
    let mut names = vec![slint::SharedString::from(crate::ui::i18n::text(
        "No category",
    ))];
    names.extend(
        ui.channel_admin
            .categories
            .iter()
            .map(|(_, name)| name.as_str().into()),
    );
    if !window
        .global::<crate::ui::slint::NavState>()
        .get_channel_admin_parent_names()
        .iter()
        .eq(names.iter().cloned())
    {
        window
            .global::<crate::ui::slint::NavState>()
            .set_channel_admin_parent_names(std::rc::Rc::new(slint::VecModel::from(names)).into());
    }
    let parent = match &ui.channel_admin.dialog {
        Some(Dialog::Create { parent_id, .. }) => parent_id.as_deref(),
        _ => None,
    };
    window
        .global::<crate::ui::slint::NavState>()
        .set_channel_admin_parent_index(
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
    window
        .global::<crate::ui::slint::NavState>()
        .set_node_structure(ui.channel_structure_supported);
    window
        .global::<crate::ui::slint::NavState>()
        .set_node_forums(ui.forum.supported);

    window
        .global::<crate::ui::slint::NavState>()
        .set_node_admin(allowed(ui));
    let dialog = ui.channel_admin.dialog.as_ref();
    window
        .global::<crate::ui::slint::NavState>()
        .set_channel_admin_open(dialog.is_some() && allowed(ui));
    window
        .global::<crate::ui::slint::NavState>()
        .set_channel_admin_operation(dialog.map(Dialog::operation).unwrap_or("").into());
    window
        .global::<crate::ui::slint::NavState>()
        .set_channel_admin_name(dialog.map(Dialog::name).unwrap_or("").into());
    window
        .global::<crate::ui::slint::NavState>()
        .set_channel_admin_kind(
            match dialog {
                Some(Dialog::Create { kind, .. }) => kind.as_str(),
                _ => "",
            }
            .into(),
        );
    window
        .global::<crate::ui::slint::NavState>()
        .set_channel_admin_busy(ui.channel_admin.pending.is_some());
    window
        .global::<crate::ui::slint::NavState>()
        .set_channel_admin_error(ui.channel_admin.error.as_str().into());
}

/// Flatten one-level categories without turning containers into channel subscriptions.
pub fn sidebar_channels(ui: &UiState, own_user_id: &str) -> Vec<crate::ui::slint::ChannelItem> {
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
            voice_members: voice_members(ui, channel, own_user_id),
        })
    };
    for channel in &visible {
        if channel.kind == "category"
            || channel.parent_id.is_none()
            || !categories
                .iter()
                .any(|parent| Some(parent.id.as_str()) == channel.parent_id.as_deref())
        {
            push(channel, false);
            if channel.kind == "category" && !ui.collapsed_categories.contains(&channel.id) {
                for child in &visible {
                    if child.parent_id.as_deref() == Some(channel.id.as_str()) {
                        push(child, true);
                    }
                }
            }
        }
    }
    result
}

/// Only known members are shown. Activity and local mute apply to the live room alone;
/// LNEx does not currently advertise remote microphone state.
fn voice_members(
    ui: &UiState,
    channel: &crate::ui::state::Channel,
    own_user_id: &str,
) -> slint::ModelRc<crate::ui::slint::MemberItem> {
    if channel.kind != "voice" {
        return Default::default();
    }
    let live = matches!(&ui.voice, crate::ui::state::VoiceUiState::Active { channel: id } if id == &channel.id);
    let members = channel
        .members
        .iter()
        .map(|device| {
            let own = device == own_user_id;
            let status = if live && own && !ui.mic_enabled {
                "muted"
            } else if live
                && ((own && ui.local_speaking)
                    || (!own && ui.remote_speaking && ui.last_remote_speaker_id == *device))
            {
                "speaking"
            } else {
                ""
            };
            let avatar = crate::ui::app::bridge::model::profile_avatar(ui, device, own_user_id);
            crate::ui::slint::MemberItem {
                user_id: device.as_str().into(),
                nickname: ui.nick_for(device).into(),
                avatar_text: crate::ui::app::bridge::model::initials(ui.nick_for(device)),
                has_avatar: avatar.size().width > 0,
                avatar,
                is_own: own,
                status: status.into(),
                presence: Default::default(),
                role_name: Default::default(),
            }
        })
        .collect::<Vec<_>>();
    std::rc::Rc::new(slint::VecModel::from(members)).into()
}
