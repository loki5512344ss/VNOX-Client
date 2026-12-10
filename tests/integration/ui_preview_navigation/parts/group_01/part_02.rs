#[test]
fn channel_preview_exposes_real_actions_and_ownership_menu() {
    use slint::Model;
    let window = window();
    navigation::show(&window, cli::Screen::Chat);
    let chat = window.global::<generated::ChatState>();
    let own = chat.invoke_message_actions(true, false, false, true);
    assert!(own.reply && own.react && own.edit && own.delete);
    let other = chat.invoke_message_actions(false, false, false, true);
    assert!(other.reply && other.react);
    assert!(!other.edit && !other.delete);
    let disabled = chat.invoke_message_actions(true, false, false, false);
    assert!(!disabled.reply && !disabled.react && !disabled.edit && !disabled.delete);
    let dm = chat.invoke_message_actions(true, true, false, true);
    assert!(
        dm.reply,
        "DM replies use the existing quoted plaintext fallback"
    );
    assert!(!dm.react && !dm.edit && !dm.delete);
    let actions =
        ["reply", "react", "edit", "copy", "delete"].map(|action| generated::ManagementAction {
            action: action.into(),
            text: action.into(),
            ..Default::default()
        });
    let menu = chat.invoke_message_menu_actions(model(actions.to_vec()));
    let visible: Vec<String> = menu.iter().map(|item| item.action.to_string()).collect();
    assert_eq!(visible, ["reply", "react", "edit", "copy", "delete"]);
}

#[test]
fn sending_preview_message_preserves_model_identity_and_existing_rows() {
    use slint::Model;
    let window = window();
    navigation::show(&window, cli::Screen::Chat);
    let chat = window.global::<generated::ChatState>();
    let before = chat.get_messages();
    let original = before.row_data(0).unwrap();
    let count = before.row_count();
    chat.set_input_text("  Привет 👩🏽‍💻\n世界  ".into());
    chat.invoke_send_message("general".into(), "  Привет 👩🏽‍💻\n世界  ".into());
    let after = chat.get_messages();
    assert!(
        before == after,
        "sending must preserve focused message selection"
    );
    assert_eq!(after.row_count(), count + 1);
    let first = after.row_data(0).unwrap();
    assert_eq!(first.message_id, original.message_id);
    assert_eq!(first.content, original.content);
    assert_eq!(first.media_source, original.media_source);
    let sent = after.row_data(count).unwrap();
    assert_eq!(sent.content, "  Привет 👩🏽‍💻\n世界  ");
    assert_eq!(sent.media_source, "  Привет 👩🏽‍💻\n世界  ");
    assert_eq!(chat.get_input_text(), "");
}

#[test]
fn category_toggle_hides_children_and_restores_them_without_joining() {
    use slint::Model;
    let window = window();
    navigation::show(&window, cli::Screen::Chat);
    let nav = window.global::<generated::NavState>();
    let channels = nav.get_channels();
    let category = channels
        .iter()
        .find(|row| row.kind == "category")
        .expect("preview must expose a category");
    let before: Vec<_> = channels.iter().map(|row| row.channel_id).collect();
    let original_members: Vec<_> = channels.iter().map(|row| row.voice_members).collect();
    assert!(
        channels
            .iter()
            .any(|row| row.parent_id == category.channel_id)
    );
    let active = nav.get_active_channel_id();
    nav.invoke_toggle_category(category.channel_id.clone());
    assert_eq!(nav.get_active_channel_id(), active);
    assert!(
        !nav.get_channels()
            .iter()
            .any(|row| row.parent_id == category.channel_id)
    );
    nav.invoke_toggle_category(category.channel_id.clone());
    assert_eq!(
        nav.get_channels()
            .iter()
            .map(|row| row.channel_id)
            .collect::<Vec<_>>(),
        before
    );
    assert_eq!(
        nav.get_channels()
            .iter()
            .map(|row| row.voice_members)
            .collect::<Vec<_>>(),
        original_members,
        "category toggles must reuse initialized portraits/member models"
    );
}

#[test]
fn sidebar_preview_uses_distinct_room_members_not_the_current_tile_list() {
    use slint::Model;
    let channels = fixtures::channels();
    let lounge = channels
        .iter()
        .find(|row| row.channel_id == "lounge")
        .unwrap();
    let workshop = channels
        .iter()
        .find(|row| row.channel_id == "workshop")
        .unwrap();
    let music = channels
        .iter()
        .find(|row| row.channel_id == "music")
        .unwrap();
    assert!(lounge.voice_members.row_count() > 0);
    assert!(workshop.voice_members.row_count() > 0);
    assert!(music.voice_members.row_count() == 0);
    assert!(!lounge.voice_members.iter().any(|member| {
        workshop
            .voice_members
            .iter()
            .any(|other| other.user_id == member.user_id)
    }));
}

#[test]
fn room_has_no_screen_shares_until_the_share_variant_is_requested() {
    use slint::Model;
    let window = window();
    let voice = window.global::<generated::VoiceState>();
    assert_eq!(voice.get_broadcasts().row_count(), 0);
    navigation::seed_screen_share(&window);
    let shares: Vec<_> = voice.get_broadcasts().iter().collect();
    assert_eq!(shares.len(), 1);
    let matching: Vec<_> = voice
        .get_voice_members()
        .iter()
        .filter(|member| member.user_id == shares[0].user_id)
        .collect();
    assert_eq!(matching.len(), 1, "exactly one tile carries the share badge");
    assert_eq!(matching[0].nickname, shares[0].name);
}
