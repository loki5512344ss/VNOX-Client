//! Navigation memory for the offline preview, using actual fixture target identifiers.
use crate::{
    MainWindow,
    cli::Screen,
    generated::{ChatState, HomeState, NavState, SessionState},
};
use slint::ComponentHandle;
use std::{cell::RefCell, collections::HashMap, rc::Rc};

#[derive(Default)]
struct Memory {
    channels: HashMap<i32, String>,
    home: Option<(String, String)>,
}

fn remember(w: &MainWindow, memory: &mut Memory) {
    let nav = w.global::<NavState>();
    if nav.get_show_dms() {
        if nav.get_show_friends() {
            memory.home = None;
        } else {
            memory.home = Some((
                w.global::<HomeState>().get_active_dm_id().to_string(),
                w.global::<ChatState>().get_dm_partner_name().to_string(),
            ));
        }
    } else if !nav.get_active_channel_id().is_empty() {
        memory.channels.insert(
            nav.get_active_guild_idx(),
            nav.get_active_channel_id().to_string(),
        );
    }
}

pub fn bind(window: &MainWindow) {
    let memory = Rc::new(RefCell::new(Memory::default()));
    {
        let weak = window.as_weak();
        let memory = memory.clone();
        window.global::<NavState>().on_show_friends_view(move || {
            let Some(w) = weak.upgrade() else {
                return;
            };
            remember(&w, &mut memory.borrow_mut());
            memory.borrow_mut().home = None;
            super::super::show(&w, Screen::Home);
            w.global::<HomeState>().set_active_dm_id("".into());
        });
    }
    {
        let weak = window.as_weak();
        let memory = memory.clone();
        window.global::<NavState>().on_show_home_view(move || {
            let Some(w) = weak.upgrade() else {
                return;
            };
            remember(&w, &mut memory.borrow_mut());
            if let Some((id, name)) = &memory.borrow().home {
                super::super::show(&w, Screen::Dm);
                w.global::<HomeState>().set_active_dm_id(id.as_str().into());
                w.global::<ChatState>()
                    .set_dm_partner_name(name.as_str().into());
            } else {
                super::super::show(&w, Screen::Home);
                w.global::<HomeState>().set_active_dm_id("".into());
            }
        });
    }
    {
        let weak = window.as_weak();
        window.global::<NavState>().on_guild_selected(move |index| {
            let Some(w) = weak.upgrade() else {
                return;
            };
            if index < -1 {
                return;
            }
            let guilds = crate::fixtures::guilds(index);
            if index >= 0 && index as usize >= guilds.len() {
                return;
            }
            remember(&w, &mut memory.borrow_mut());
            let id = memory
                .borrow()
                .channels
                .get(&index)
                .cloned()
                .unwrap_or_else(|| "general".into());
            // Fixture channel IDs, not names, determine the restored destination.
            let target = crate::fixtures::channels()
                .into_iter()
                .find(|c| c.channel_id == id || c.name == id);
            super::super::show(&w, Screen::Chat);
            w.global::<NavState>().set_active_guild_idx(index);
            w.global::<NavState>().set_guilds(crate::model(guilds));
            if let Some(channel) = target {
                w.global::<NavState>()
                    .invoke_channel_selected(channel.channel_id);
            }
        });
    }
    let weak = window.as_weak();
    window
        .global::<SessionState>()
        .on_presence_selected(move |status| {
            if let Some(w) = weak.upgrade() {
                w.global::<SessionState>().set_own_presence(status);
            }
        });
}
