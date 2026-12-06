use crate::AppState;
use crate::ui;
use crate::ui::slint::MainWindow;
use slint::ComponentHandle;
use std::{cell::RefCell, rc::Rc};
use vnox_client::proto::types::NetCommand;

pub(super) fn wire(window: &MainWindow, state: &Rc<RefCell<AppState>>) {
    {
        let state = state.clone();
        window
            .global::<crate::ui::slint::NavState>()
            .on_channel_selected(move |id| {
                let id = id.to_string();
                let mut s = state.borrow_mut();
                let kind = s
                    .ui
                    .channels
                    .iter()
                    .find(|channel| channel.id == id && channel.guild_id == s.ui.active_guild_id)
                    .map(|channel| channel.kind.as_str())
                    .unwrap_or("")
                    .to_owned();
                if kind == "forum" {
                    ui::forum::select(&mut s, &id);
                    return;
                }
                let send_join = match kind.as_str() {
                    "voice" => s.ui.request_voice_join(&id),
                    "text" => {
                        s.ui.select_text_channel(id.clone());
                        true
                    }
                    _ => return,
                };
                let net = s.net.clone();
                drop(s);
                if send_join {
                    tokio::spawn(async move {
                        net.send(NetCommand::JoinChannel { channel_id: id }).await;
                    });
                }
            });
    }

    {
        let state = state.clone();
        window
            .global::<crate::ui::slint::NavState>()
            .on_guild_selected(move |idx| {
                let mut s = state.borrow_mut();
                s.ui.active_guild_id = if idx >= 0 {
                    s.ui.guilds
                        .get(idx as usize)
                        .map(|guild| guild.guild_id.clone())
                } else {
                    None
                };
                s.ui.browsing_dms = false;
                let destination =
                    s.ui.channels
                        .iter()
                        .find(|channel| {
                            channel.kind == "text"
                                && (s.ui.active_guild_id.is_none()
                                    || channel.guild_id == s.ui.active_guild_id)
                        })
                        .map(|channel| channel.id.clone());
                if let Some(channel_id) = destination {
                    s.ui.select_text_channel(channel_id.clone());
                    let net = s.net.clone();
                    tokio::spawn(async move {
                        net.send(NetCommand::JoinChannel { channel_id }).await;
                    });
                } else {
                    s.ui.active_dm_id = None;
                    s.ui.active_channel = None;
                    s.ui.showing_voice = false;
                }
            });
    }

    {
        let state = state.clone();
        window
            .global::<crate::ui::slint::HomeState>()
            .on_dm_selected(move |dm_id| {
                let mut s = state.borrow_mut();
                let id = dm_id.to_string();
                if s.ui.dm_conversations.iter().any(|c| c.dm_id == id) {
                    s.ui.select_dm(id.clone());
                    if let Some(dm) = s.ui.dm_conversations.iter_mut().find(|c| c.dm_id == id) {
                        dm.unread_count = 0;
                    }
                    let net = s.net.clone();
                    tokio::spawn(async move {
                        net.send(NetCommand::DmReadAck { dm_id: id }).await;
                    });
                }
            });
    }
}
