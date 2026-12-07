use super::menu::{create_in, open_menu};
use super::{
    ConnState, Dialog, Duration, Instant, NetCommand, NetEvent, UiState, open, prepare,
    prepare_for_session, receive, sidebar_channels, tick,
};

#[path = "ui__channel_admin__menu.rs"]
mod integration_menu;

fn admin() -> UiState {
    UiState {
        node_admin: true,
        conn: ConnState::Connected {
            session_id: "fixture".into(),
            node_name: "Fixture server".into(),
        },
        central_account: Some(crate::net::account::AccountSummary {
            user_id: "fixture-account".into(),
            handle: "fixture".into(),
            display_name: "Fixture".into(),
            avatar_url: None,
            profile_complete: false,
        }),
        channels: vec![
            crate::ui::state::Channel {
                id: "global".into(),
                name: "General".into(),
                kind: "text".into(),
                guild_id: None,
                parent_id: None,
                position: 0,
                members: vec![],
            },
            crate::ui::state::Channel {
                id: "guild-channel".into(),
                name: "Guild".into(),
                kind: "voice".into(),
                guild_id: Some("guild".into()),
                parent_id: None,
                position: 0,
                members: vec![],
            },
        ],
        ..Default::default()
    }
}
#[test]
fn every_management_command_is_scoped_to_the_session_that_prepared_it() {
    for (operation, value) in [
        ("create", "text"),
        ("rename", "global"),
        ("delete", "global"),
    ] {
        let mut ui = admin();
        open(&mut ui, operation, value);
        if let Some(Dialog::Create { name, .. }) = &mut ui.channel_admin.dialog {
            *name = "New".into();
        }
        let command = prepare_for_session(&mut ui).unwrap();
        ui.conn = ConnState::Connected {
            session_id: "replacement-session".into(),
            node_name: "Other node".into(),
        };
        match command {
            NetCommand::ForSession {
                session_id,
                command,
            } => {
                assert_eq!(session_id, "fixture");
                assert!(matches!(
                    *command,
                    NetCommand::ChannelCreate { .. }
                        | NetCommand::ChannelEdit { .. }
                        | NetCommand::ChannelDelete { .. }
                ));
            }
            _ => panic!("management command escaped its original session"),
        }
    }
}
#[test]
fn capability_and_global_scope_are_rechecked_for_every_action() {
    let mut ui = admin();
    ui.node_admin = false;
    open(&mut ui, "create", "text");
    assert!(ui.channel_admin.dialog.is_none());
    ui.node_admin = true;
    open(&mut ui, "rename", "guild-channel");
    assert!(ui.channel_admin.dialog.is_none());
    ui.active_guild_id = Some("guild".into());
    open(&mut ui, "create", "text");
    assert!(ui.channel_admin.dialog.is_none());
    ui.active_guild_id = None;
    open(&mut ui, "create", "text");
    ui.node_admin = false;
    assert!(prepare(&mut ui).is_none());
    tick(&mut ui);
    assert!(ui.channel_admin.dialog.is_none());
}
#[test]
fn create_keeps_stable_id_and_draft_until_matching_server_confirmation() {
    let mut ui = admin();
    open(&mut ui, "create", "voice");
    if let Some(Dialog::Create { name, .. }) = &mut ui.channel_admin.dialog {
        *name = "  New room  ".into();
    }
    let before = ui.channels.len();
    let id = match prepare(&mut ui).unwrap() {
        NetCommand::ChannelCreate {
            channel_id,
            channel_name,
            kind,
            guild_id,
            ..
        } => {
            assert_eq!(channel_name, "New room");
            assert_eq!(kind, "voice");
            assert!(guild_id.is_none());
            channel_id
        }
        _ => panic!(),
    };
    assert_eq!(ui.channels.len(), before);
    assert!(prepare(&mut ui).is_none());
    receive(
        &mut ui,
        &NetEvent::ChannelCreated {
            channel_id: "unrelated".into(),
            channel_name: "Other".into(),
            kind: "voice".into(),
            guild_id: None,
            parent_id: None,
            position: 0,
        },
    );
    assert!(ui.channel_admin.pending.is_some());
    receive(
        &mut ui,
        &NetEvent::Error {
            code: 1,
            message: "permission denied".into(),
        },
    );
    assert!(ui.channel_admin.pending.is_none());
    assert!(!ui.channel_admin.error.is_empty());
    assert_eq!(ui.channel_admin.dialog.as_ref().unwrap().id(), id);
    assert!(prepare(&mut ui).is_some());
    receive(
        &mut ui,
        &NetEvent::ChannelState {
            channel_id: id,
            channel_name: "New room".into(),
            kind: "voice".into(),
            guild_id: None,
            parent_id: None,
            position: 0,
            members: vec![],
            voice_endpoint: String::new(),
        },
    );
    assert!(ui.channel_admin.dialog.is_none());
}
#[test]
fn rename_and_delete_require_submit_and_matching_ack_and_handle_disconnect() {
    let mut ui = admin();
    open(&mut ui, "rename", "global");
    if let Some(Dialog::Rename { name, .. }) = &mut ui.channel_admin.dialog {
        *name = "Renamed".into();
    }
    assert!(
        matches!(prepare(&mut ui),Some(NetCommand::ChannelEdit{channel_name,..}) if channel_name=="Renamed")
    );
    receive(
        &mut ui,
        &NetEvent::ChannelEdited {
            channel_id: "global".into(),
            channel_name: "Renamed".into(),
            parent_id: None,
            position: None,
        },
    );
    assert!(ui.channel_admin.dialog.is_none());
    open(&mut ui, "delete", "global");
    assert!(ui.channel_admin.pending.is_none());
    assert_eq!(ui.channels.len(), 2);
    assert!(
        matches!(prepare(&mut ui),Some(NetCommand::ChannelDelete{channel_id}) if channel_id=="global")
    );
    receive(
        &mut ui,
        &NetEvent::Disconnected {
            reason: "fixture".into(),
            will_retry: false,
        },
    );
    assert!(!ui.node_admin);
    assert!(ui.channel_admin.dialog.is_none());
}
#[test]
fn invalid_names_and_timeout_do_not_mutate_channels_or_duplicate_requests() {
    let mut ui = admin();
    open(&mut ui, "create", "text");
    assert!(prepare(&mut ui).is_none());
    if let Some(Dialog::Create { name, .. }) = &mut ui.channel_admin.dialog {
        *name = "bad\nname".into();
    }
    assert!(prepare(&mut ui).is_none());
    if let Some(Dialog::Create { name, .. }) = &mut ui.channel_admin.dialog {
        *name = "Valid".into();
    }
    assert!(prepare(&mut ui).is_some());
    ui.channel_admin.pending = Some(Instant::now() - Duration::from_secs(11));
    tick(&mut ui);
    assert!(ui.channel_admin.pending.is_none());
    assert!(!ui.channel_admin.error.is_empty());
    assert_eq!(ui.channels.len(), 2);
}

fn titles(ui: &UiState) -> Vec<&'static str> {
    ui.channel_admin
        .menu
        .as_ref()
        .map(|menu| menu.actions.iter().map(|a| a.action).collect())
        .unwrap_or_default()
}
#[test]
fn old_gateways_never_get_category_or_forum_dialogs_or_packets() {
    let mut ui = admin();
    for kind in ["category", "forum"] {
        open(&mut ui, "create", kind);
        assert!(
            ui.channel_admin.dialog.is_none(),
            "{kind} needs a capability"
        );
    }
    ui.channel_structure_supported = true;
    open(&mut ui, "create", "category");
    assert!(ui.channel_admin.dialog.is_some());
    if let Some(Dialog::Create { name, .. }) = &mut ui.channel_admin.dialog {
        *name = "Cat".into();
    }
    ui.channel_structure_supported = false;
    assert!(
        prepare(&mut ui).is_none(),
        "capability is rechecked on submit"
    );
}
#[test]
fn non_admin_cannot_open_menus_or_dialogs() {
    let mut ui = admin();
    ui.node_admin = false;
    open(&mut ui, "create", "text");
    assert!(ui.channel_admin.dialog.is_none());
    open_menu(&mut ui, false, "", 1.0, 1.0);
    assert!(ui.channel_admin.menu.is_none());
    assert!(prepare(&mut ui).is_none());
}
#[test]
fn create_inside_category_carries_parent_and_stale_session_menu_is_dropped() {
    let mut ui = admin();
    ui.channel_structure_supported = true;
    ui.channels.push(crate::ui::state::Channel {
        id: "cat".into(),
        name: "Category".into(),
        kind: "category".into(),
        guild_id: None,
        parent_id: None,
        position: 0,
        members: vec![],
    });
    open_menu(&mut ui, false, "cat", 1.0, 1.0);
    let actions = titles(&ui);
    assert!(actions.contains(&"text") && actions.contains(&"voice"));
    create_in(&mut ui, "text", "cat");
    if let Some(Dialog::Create { name, .. }) = &mut ui.channel_admin.dialog {
        *name = "Inside".into();
    }
    let command = Box::new(prepare(&mut ui).unwrap());
    assert!(
        matches!(*command, NetCommand::ChannelCreate { parent_id: Some(ref p), .. } if p == "cat")
    );
    open_menu(&mut ui, false, "cat", 1.0, 1.0);
    ui.conn = ConnState::Connected {
        session_id: "other".into(),
        node_name: "x".into(),
    };
    tick(&mut ui);
    assert!(ui.channel_admin.menu.is_none());
}

#[test]
fn sidebar_voice_members_belong_to_each_known_room_only() {
    use slint::Model;
    let mut ui = UiState::default();
    ui.user_names.insert("alice".into(), "Alice".into());
    for (id, kind, members) in [
        ("lounge", "voice", vec!["alice".into()]),
        ("unknown", "voice", vec![]),
        ("text", "text", vec!["alice".into()]),
    ] {
        ui.channels.push(crate::ui::state::Channel {
            id: id.into(),
            name: id.into(),
            kind: kind.into(),
            guild_id: None,
            parent_id: None,
            position: 0,
            members,
        });
    }
    let rows = sidebar_channels(&ui, "me");
    let lounge = rows.iter().find(|row| row.channel_id == "lounge").unwrap();
    assert_eq!(lounge.voice_members.row_count(), 1);
    let alice = lounge.voice_members.row_data(0).unwrap();
    assert_eq!(alice.nickname, "Alice");
    assert_eq!(alice.status, "");
    assert!(!alice.has_avatar);
    for id in ["unknown", "text"] {
        assert_eq!(
            rows.iter()
                .find(|row| row.channel_id == id)
                .unwrap()
                .voice_members
                .row_count(),
            0
        );
    }
}

#[test]
fn sidebar_speaking_and_muted_state_are_scoped_to_the_live_room() {
    use slint::Model;
    let mut ui = UiState::default();
    ui.voice = crate::ui::state::VoiceUiState::Active {
        channel: "live".into(),
    };
    ui.mic_enabled = false;
    ui.remote_speaking = true;
    ui.last_remote_speaker_id = "alice".into();
    for id in ["live", "old"] {
        ui.channels.push(crate::ui::state::Channel {
            id: id.into(),
            name: id.into(),
            kind: "voice".into(),
            guild_id: None,
            parent_id: None,
            position: 0,
            members: vec!["me".into(), "alice".into()],
        });
    }
    let rows = sidebar_channels(&ui, "me");
    let members = &rows
        .iter()
        .find(|row| row.channel_id == "live")
        .unwrap()
        .voice_members;
    assert_eq!(members.row_data(0).unwrap().status, "muted");
    assert_eq!(members.row_data(1).unwrap().status, "speaking");
    assert!(
        rows.iter()
            .find(|row| row.channel_id == "old")
            .unwrap()
            .voice_members
            .iter()
            .all(|member| member.status.is_empty())
    );
}

#[test]
fn sidebar_categories_keep_position_and_hide_children_on_collapse() {
    let mut ui = UiState::default();
    for (id, kind, parent, position) in [
        ("late", "category", None, 30),
        ("early", "category", None, 10),
        ("second", "voice", Some("early"), 2),
        ("first", "text", Some("early"), 1),
        ("orphan", "text", Some("missing"), 0),
        ("outside", "text", None, 40),
    ] {
        ui.channels.push(crate::ui::state::Channel {
            id: id.into(),
            name: id.into(),
            kind: kind.into(),
            guild_id: None,
            parent_id: parent.map(str::to_owned),
            position,
            members: vec![],
        });
    }
    let ids = |ui: &UiState| {
        sidebar_channels(ui, "me")
            .iter()
            .map(|row| row.channel_id.to_string())
            .collect::<Vec<_>>()
    };
    assert_eq!(
        ids(&ui),
        ["orphan", "early", "first", "second", "late", "outside"]
    );
    ui.collapsed_categories.insert("early".into());
    assert_eq!(ids(&ui), ["orphan", "early", "late", "outside"]);
    assert!(
        sidebar_channels(&ui, "me")
            .iter()
            .find(|row| row.channel_id == "early")
            .unwrap()
            .collapsed
    );
}
