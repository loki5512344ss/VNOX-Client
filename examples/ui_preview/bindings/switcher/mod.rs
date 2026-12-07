//! Preview uses the same pure search/ranking implementation as the live client.
#[path = "../../../../src/ui/nav/switcher/types.rs"]
mod types;
use types::{SwitchCandidate, SwitchTarget};
#[path = "../../../../src/ui/nav/switcher/search.rs"]
mod search;
use crate::{
    MainWindow,
    generated::{HomeState, NavState, SessionState, SettingsState, SwitchItem, SwitcherState},
};
use slint::ComponentHandle;
use std::{cell::RefCell, rc::Rc};
#[path = "memory.rs"]
pub(super) mod memory;

fn candidates() -> Vec<SwitchCandidate> {
    let mut result: Vec<_> = crate::fixtures::channels()
        .into_iter()
        .filter(|c| c.kind != "category")
        .map(|c| {
            let target = if c.kind == "voice" {
                SwitchTarget::Voice {
                    guild_id: None,
                    channel_id: c.channel_id.to_string(),
                }
            } else {
                SwitchTarget::Channel {
                    guild_id: None,
                    channel_id: c.channel_id.to_string(),
                }
            };
            SwitchCandidate {
                key: c.channel_id.to_string(),
                label: c.name.to_string(),
                context: "VNOX Community".into(),
                target,
            }
        })
        .collect();
    result.extend(
        crate::fixtures::dms()
            .into_iter()
            .map(|dm| SwitchCandidate {
                key: dm.dm_id.to_string(),
                label: dm.name.to_string(),
                context: "Direct messages".into(),
                target: SwitchTarget::Dm(dm.dm_id.to_string()),
            }),
    );
    result.extend(
        crate::fixtures::friends()
            .into_iter()
            .map(|f| SwitchCandidate {
                key: f.user_id.to_string(),
                label: f.nickname.to_string(),
                context: "Friends".into(),
                target: SwitchTarget::Person(f.user_id.to_string()),
            }),
    );
    for (key, label, target) in [
        ("friends", "Friends", SwitchTarget::Friends),
        ("settings", "Settings", SwitchTarget::Settings),
        (
            "connect",
            "Connect to another node…",
            SwitchTarget::ConnectNode,
        ),
    ] {
        result.push(SwitchCandidate {
            key: key.into(),
            label: label.into(),
            context: String::new(),
            target,
        });
    }
    result
}

fn refresh(
    window: &MainWindow,
    rows: &RefCell<Vec<SwitchCandidate>>,
    recent: &[String],
    query: &str,
) {
    let result = search::search(&candidates(), recent, query);
    window.global::<SwitcherState>().set_results(crate::model(
        result
            .iter()
            .map(|c| SwitchItem {
                key: c.key.as_str().into(),
                label: c.label.as_str().into(),
                context: c.context.as_str().into(),
                kind: c.icon().into(),
            })
            .collect(),
    ));
    *rows.borrow_mut() = result;
    window.global::<SwitcherState>().set_selected(0);
}

pub fn bind(window: &MainWindow) {
    let rows = Rc::new(RefCell::new(Vec::new()));
    let recent = Rc::new(RefCell::new(Vec::<String>::new()));
    {
        let weak = window.as_weak();
        let rows = rows.clone();
        let recent = recent.clone();
        window.global::<SwitcherState>().on_show(move || {
            if let Some(w) = weak.upgrade() {
                w.global::<SwitcherState>().set_query("".into());
                refresh(&w, &rows, &recent.borrow(), "");
                w.global::<SwitcherState>().set_open(true);
            }
        });
    }
    {
        let weak = window.as_weak();
        let rows = rows.clone();
        let recent = recent.clone();
        window
            .global::<SwitcherState>()
            .on_query_edited(move |query| {
                if let Some(w) = weak.upgrade() {
                    refresh(&w, &rows, &recent.borrow(), &query);
                }
            });
    }
    {
        let weak = window.as_weak();
        let rows = rows.clone();
        window
            .global::<SwitcherState>()
            .on_move_selection(move |delta| {
                if let Some(w) = weak.upgrade() {
                    let current = w.global::<SwitcherState>().get_selected().max(0) as usize;
                    w.global::<SwitcherState>()
                        .set_selected(
                            search::moved_selection(current, delta, rows.borrow().len()) as i32
                        );
                }
            });
    }
    {
        let weak = window.as_weak();
        window.global::<SwitcherState>().on_close(move || {
            if let Some(w) = weak.upgrade() {
                w.global::<SwitcherState>().set_open(false);
            }
        });
    }
    {
        let weak = window.as_weak();
        window.global::<SwitcherState>().on_activate(move |index| {
            let Some(w) = weak.upgrade() else {
                return;
            };
            let Some(item) = usize::try_from(index)
                .ok()
                .and_then(|i| rows.borrow().get(i).cloned())
            else {
                return;
            };
            recent.borrow_mut().retain(|key| key != &item.key);
            recent.borrow_mut().insert(0, item.key);
            w.global::<SwitcherState>().set_open(false);
            w.global::<SettingsState>().set_settings_open(false);
            match item.target {
                SwitchTarget::Channel { channel_id, .. }
                | SwitchTarget::Voice { channel_id, .. } => w
                    .global::<NavState>()
                    .invoke_channel_selected(channel_id.into()),
                SwitchTarget::Dm(id) => w.global::<HomeState>().invoke_dm_selected(id.into()),
                SwitchTarget::Person(id) => w.global::<HomeState>().invoke_start_dm(id.into()),
                SwitchTarget::Friends => w.global::<NavState>().invoke_show_friends_view(),
                SwitchTarget::Settings => w.global::<SettingsState>().invoke_open_settings(),
                SwitchTarget::ConnectNode => w.global::<SessionState>().set_node_list_open(true),
            }
        });
    }
}
