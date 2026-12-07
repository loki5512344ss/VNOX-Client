//! Preview category interaction uses the same advertised parent relationship as production.
use crate::generated::{MainWindow, NavState};
use slint::{ComponentHandle, Model};
use std::{cell::RefCell, collections::HashSet, rc::Rc};
#[path = "../../../src/ui/nav/model/channels.rs"]
mod channels_model;

pub fn bind(window: &MainWindow) {
    // Reuse the initialized portraits and member models instead of generating
    // every supersampled fixture again on the UI thread for each mouse/key event.
    let channels: Vec<_> = window.global::<NavState>().get_channels().iter().collect();
    let collapsed = Rc::new(RefCell::new(HashSet::<String>::new()));
    let weak = window.as_weak();
    window.global::<NavState>().on_toggle_category(move |id| {
        let Some(window) = weak.upgrade() else { return };
        let mut collapsed = collapsed.borrow_mut();
        if !channels
            .iter()
            .any(|row| row.channel_id == id && row.kind == "category")
        {
            return;
        }
        if !collapsed.remove(id.as_str()) {
            collapsed.insert(id.to_string());
        }
        let rows = channels
            .iter()
            .cloned()
            .filter_map(|mut row| {
                if collapsed.contains(row.parent_id.as_str()) {
                    return None;
                }
                row.collapsed = collapsed.contains(row.channel_id.as_str());
                Some(row)
            })
            .collect();
        channels_model::sync(
            window.global::<NavState>().get_channels(),
            rows,
            |row| row.channel_id.clone(),
            |model| window.global::<NavState>().set_channels(model),
        );
    });
}
