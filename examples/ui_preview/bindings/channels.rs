//! Preview category interaction uses the same advertised parent relationship as production.
use crate::generated::{MainWindow, NavState};
use slint::ComponentHandle;
use std::{cell::RefCell, collections::HashSet, rc::Rc};

pub fn bind(window: &MainWindow) {
    let collapsed = Rc::new(RefCell::new(HashSet::<String>::new()));
    let weak = window.as_weak();
    window.global::<NavState>().on_toggle_category(move |id| {
        let Some(window) = weak.upgrade() else { return };
        let mut collapsed = collapsed.borrow_mut();
        if !crate::fixtures::channels()
            .iter()
            .any(|row| row.channel_id == id && row.kind == "category")
        {
            return;
        }
        if !collapsed.remove(id.as_str()) {
            collapsed.insert(id.to_string());
        }
        let rows = crate::fixtures::channels()
            .into_iter()
            .filter_map(|mut row| {
                if collapsed.contains(row.parent_id.as_str()) {
                    return None;
                }
                row.collapsed = collapsed.contains(row.channel_id.as_str());
                Some(row)
            })
            .collect();
        window.global::<NavState>().set_channels(crate::model(rows));
    });
}
