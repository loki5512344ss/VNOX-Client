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
