//! Keyboard navigation uses the same projected order and callbacks as the sidebar.
use super::keyboard_types::{HomeState, MainWindow, NavState};
use slint::{ComponentHandle, Model};

pub(crate) fn wire(window: &MainWindow) {
    let weak = window.as_weak();
    window
        .global::<NavState>()
        .on_navigate_relative(move |delta, unread| {
            let Some(window) = weak.upgrade() else { return };
            let nav = window.global::<NavState>();
            if nav.get_show_dms() {
                let home = window.global::<HomeState>();
                let rows: Vec<_> = home.get_dm_conversations().iter().collect();
                let current = rows
                    .iter()
                    .position(|row| row.dm_id == home.get_active_dm_id());
                let count = rows.len();
                if count == 0 {
                    return;
                }
                let start = current
                    .map(|i| i as i32)
                    .unwrap_or(if delta < 0 { 0 } else { -1 });
                for step in 1..=count {
                    let index =
                        (start + delta.signum() * step as i32).rem_euclid(count as i32) as usize;
                    if !unread || rows[index].unread > 0 {
                        home.invoke_dm_selected(rows[index].dm_id.clone());
                        break;
                    }
                }
            } else if !unread {
                let rows: Vec<_> = nav
                    .get_channels()
                    .iter()
                    .filter(|row| row.kind != "category")
                    .collect();
                let count = rows.len();
                if count == 0 {
                    return;
                }
                let current = rows
                    .iter()
                    .position(|row| row.channel_id == nav.get_active_channel_id());
                let start = current
                    .map(|i| i as i32)
                    .unwrap_or(if delta < 0 { 0 } else { -1 });
                let index = (start + delta.signum()).rem_euclid(count as i32) as usize;
                nav.invoke_channel_selected(rows[index].channel_id.clone());
            }
        });
    let weak = window.as_weak();
    window.global::<NavState>().on_cycle_server(move |delta| {
        let Some(window) = weak.upgrade() else { return };
        let nav = window.global::<NavState>();
        let count = nav.get_guilds().row_count() as i32 + 1;
        let index = (nav.get_active_guild_idx() + 1 + delta.signum()).rem_euclid(count) - 1;
        nav.invoke_guild_selected(index);
    });
}
