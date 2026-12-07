use super::switcher::{self, SwitchCandidate, SwitchTarget};
use crate::{
    AppState,
    ui::slint::{
        HomeState, MainWindow, NavState, SessionState, SettingsState, SwitchItem, SwitcherState,
    },
};
use slint::{ComponentHandle, ModelRc, VecModel};
use std::{cell::RefCell, rc::Rc};

#[derive(Default)]
struct Runtime {
    scope: Option<(String, String)>,
    recent: Vec<String>,
    results: Vec<SwitchCandidate>,
}

fn refresh(window: &MainWindow, state: &AppState, runtime: &mut Runtime, query: &str) {
    if runtime.scope != state.ui.olm_scope {
        runtime.recent.clear();
        runtime.scope = state.ui.olm_scope.clone();
    }
    runtime.results = switcher::search(
        &switcher::model::candidates(&state.ui),
        &runtime.recent,
        query,
    );
    let rows: Vec<_> = runtime
        .results
        .iter()
        .map(|item| SwitchItem {
            key: item.key.as_str().into(),
            label: item.label.as_str().into(),
            context: item.context.as_str().into(),
            kind: item.icon().into(),
        })
        .collect();
    window
        .global::<SwitcherState>()
        .set_results(ModelRc::new(VecModel::from(rows)));
    window.global::<SwitcherState>().set_selected(0);
}

pub(crate) fn wire(window: &MainWindow, state: &Rc<RefCell<AppState>>) {
    super::keyboard::wire(window);
    {
        let state = state.clone();
        window
            .global::<SessionState>()
            .on_presence_selected(move |status| {
                if !matches!(status.as_str(), "online" | "idle" | "dnd" | "offline") {
                    return;
                }
                let state = state.borrow();
                if !matches!(state.ui.conn, crate::ui::state::ConnState::Connected { .. }) {
                    return;
                }
                let net = state.net.clone();
                let presence = state
                    .ui
                    .central_account
                    .as_ref()
                    .and_then(|account| state.ui.presences.get(&account.user_id))
                    .or_else(|| {
                        state
                            .ui
                            .olm_scope
                            .as_ref()
                            .and_then(|(_, id)| state.ui.presences.get(id))
                    });
                let command = crate::proto::types::NetCommand::PresenceUpdate {
                    status: status.to_string(),
                    custom_status: presence.and_then(|p| p.custom_status.clone()),
                    activity: presence.and_then(|p| p.activity.clone()),
                    activity_text: presence.and_then(|p| p.activity_text.clone()),
                };
                tokio::spawn(async move {
                    net.send(command).await;
                });
            });
    }
    let runtime = Rc::new(RefCell::new(Runtime::default()));
    {
        let weak = window.as_weak();
        let state = state.clone();
        let runtime = runtime.clone();
        window.global::<SwitcherState>().on_show(move || {
            let Some(window) = weak.upgrade() else {
                return;
            };
            if !window.global::<SessionState>().get_account_authenticated() {
                return;
            }
            window.global::<SwitcherState>().set_query("".into());
            refresh(&window, &state.borrow(), &mut runtime.borrow_mut(), "");
            window.global::<SwitcherState>().set_open(true);
        });
    }
    {
        let weak = window.as_weak();
        window.global::<SwitcherState>().on_close(move || {
            if let Some(window) = weak.upgrade() {
                window.global::<SwitcherState>().set_open(false);
            }
        });
    }
    {
        let weak = window.as_weak();
        let state = state.clone();
        let runtime = runtime.clone();
        window
            .global::<SwitcherState>()
            .on_query_edited(move |query| {
                if let Some(window) = weak.upgrade() {
                    refresh(&window, &state.borrow(), &mut runtime.borrow_mut(), &query);
                }
            });
    }
    {
        let weak = window.as_weak();
        let runtime = runtime.clone();
        window
            .global::<SwitcherState>()
            .on_move_selection(move |delta| {
                if let Some(window) = weak.upgrade() {
                    let current = window.global::<SwitcherState>().get_selected().max(0) as usize;
                    window
                        .global::<SwitcherState>()
                        .set_selected(switcher::moved_selection(
                            current,
                            delta,
                            runtime.borrow().results.len(),
                        ) as i32);
                }
            });
    }
    {
        let weak = window.as_weak();
        let state = state.clone();
        window.global::<SwitcherState>().on_activate(move |index| {
            let Some(window) = weak.upgrade() else {
                return;
            };
            let Some(item) = usize::try_from(index)
                .ok()
                .and_then(|i| runtime.borrow().results.get(i).cloned())
            else {
                return;
            };
            // Revalidate against live data; an open overlay may outlive a channel deletion or node switch.
            if runtime.borrow().scope != state.borrow().ui.olm_scope
                || !switcher::model::candidates(&state.borrow().ui)
                    .iter()
                    .any(|c| c.key == item.key && c.target == item.target)
            {
                return;
            }
            {
                let mut runtime = runtime.borrow_mut();
                runtime.recent.retain(|key| key != &item.key);
                runtime.recent.insert(0, item.key);
                runtime.recent.truncate(6);
            }
            window.global::<SwitcherState>().set_open(false);
            window.global::<SettingsState>().invoke_close_settings();
            match item.target {
                SwitchTarget::Channel {
                    guild_id,
                    channel_id,
                }
                | SwitchTarget::Voice {
                    guild_id,
                    channel_id,
                } => {
                    state.borrow_mut().ui.active_guild_id = guild_id;
                    window
                        .global::<NavState>()
                        .invoke_channel_selected(channel_id.into());
                }
                SwitchTarget::Dm(id) => window.global::<HomeState>().invoke_dm_selected(id.into()),
                SwitchTarget::Person(account) => {
                    window.global::<HomeState>().invoke_start_dm(account.into())
                }
                SwitchTarget::Friends => window.global::<NavState>().invoke_show_friends_view(),
                SwitchTarget::Settings => window.global::<SettingsState>().invoke_open_settings(),
                SwitchTarget::ConnectNode => {
                    window.global::<SessionState>().set_node_list_open(true)
                }
            }
        });
    }
    {
        let weak = window.as_weak();
        let state = state.clone();
        window
            .global::<SessionState>()
            .on_retry_connection(move || {
                if let Some(window) = weak.upgrade() {
                    let address = state.borrow().ui.connect_input.clone();
                    window
                        .global::<SessionState>()
                        .invoke_connect(address.into());
                }
            });
    }
}
