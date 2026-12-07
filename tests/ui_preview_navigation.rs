use slint::ComponentHandle;
#[allow(clippy::unwrap_used, clippy::panic, clippy::todo)]
mod generated {
    slint::include_modules!();
}
use generated::{
    BookmarkItem, ChannelItem, DmItem, ForumTopicItem, FriendItem, GuildItem, MainWindow,
    MemberItem, MessageItem, ReactionItem, VoiceMemberItem,
};
#[path = "../examples/ui_preview/cli.rs"]
mod cli;
#[path = "../examples/ui_preview/fixtures.rs"]
mod fixtures;
#[path = "../examples/ui_preview/navigation.rs"]
mod navigation;

use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType};
use slint::platform::{Platform, PlatformError, WindowAdapter};
use slint::{ModelRc, VecModel};
use std::rc::Rc;

fn model<T: Clone + 'static>(rows: Vec<T>) -> ModelRc<T> {
    Rc::new(VecModel::from(rows)).into()
}

struct HeadlessPlatform;

impl Platform for HeadlessPlatform {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, PlatformError> {
        Ok(MinimalSoftwareWindow::new(RepaintBufferType::ReusedBuffer))
    }
}

fn window() -> MainWindow {
    thread_local! {
        static PLATFORM: () = slint::platform::set_platform(Box::new(HeadlessPlatform))
            .expect("install headless Slint platform");
    }
    PLATFORM.with(|_| {});
    let window = MainWindow::new().expect("create headless preview window");
    window
        .global::<generated::SessionState>()
        .set_bookmarks(model(fixtures::bookmarks()));
    window
        .global::<generated::NavState>()
        .set_guilds(model(fixtures::guilds(0)));
    window
        .global::<generated::NavState>()
        .set_channels(model(fixtures::channels()));
    window
        .global::<generated::HomeState>()
        .set_dm_conversations(model(fixtures::dms()));
    window
        .global::<generated::ChatState>()
        .set_messages(model(fixtures::messages()));
    window
        .global::<generated::ChatState>()
        .set_members(model(fixtures::members()));
    window
        .global::<generated::HomeState>()
        .set_friends(model(fixtures::friends()));
    window
        .global::<generated::VoiceState>()
        .set_voice_members(model(fixtures::voice_members()));
    window
        .global::<generated::ChatState>()
        .set_forum_topics(model(fixtures::topics()));
    window
        .global::<generated::NavState>()
        .set_active_channel_id("general".into());
    window
        .global::<generated::NavState>()
        .set_active_channel_name("general".into());
    window
        .global::<generated::VoiceState>()
        .set_voice_channel_name("Lounge".into());
    window
        .global::<generated::ChatState>()
        .set_forum_channel_name("ideas-and-feedback".into());
    navigation::bind(&window);
    window
}

#[test]
fn friends_tabs_change_the_visible_selection() {
    let window = window();
    navigation::show(&window, cli::Screen::Home);
    window
        .global::<generated::HomeState>()
        .set_friends_active_tab("all".into());
    for tab in ["online", "pending", "blocked", "all"] {
        window
            .global::<generated::HomeState>()
            .invoke_friends_tab_changed(tab.into());
        assert_eq!(
            window
                .global::<generated::HomeState>()
                .get_friends_active_tab(),
            tab
        );
        assert!(window.global::<generated::NavState>().get_show_friends());
    }
}

#[test]
fn dm_header_keeps_the_selected_person_avatar_and_initials_fallback() {
    let window = window();
    navigation::show(&window, cli::Screen::Dm);
    let chat = window.global::<generated::ChatState>();
    let maya = fixtures::members().remove(1);
    assert_eq!(chat.get_dm_partner_name(), maya.nickname);
    assert!(chat.get_dm_partner_has_avatar());
    assert_eq!(
        chat.get_dm_partner_avatar()
            .to_rgba8()
            .expect("header pixels")
            .as_slice(),
        maya.avatar.to_rgba8().expect("member pixels").as_slice()
    );
    for person in fixtures::friends() {
        window
            .global::<generated::HomeState>()
            .invoke_start_dm(person.user_id.clone());
        assert_eq!(chat.get_dm_partner_id(), person.user_id);
        assert_eq!(chat.get_dm_partner_name(), person.nickname);
        assert_eq!(chat.get_dm_partner_initials(), person.avatar_text);
        assert_eq!(chat.get_dm_partner_has_avatar(), person.has_avatar);
        if person.has_avatar {
            assert_eq!(
                chat.get_dm_partner_avatar()
                    .to_rgba8()
                    .expect("header pixels")
                    .as_slice(),
                person.avatar.to_rgba8().expect("friend pixels").as_slice()
            );
        } else {
            assert_eq!(chat.get_dm_partner_avatar().size().width, 0);
        }
    }
}

#[test]
fn cli_forum_selects_its_channel_instead_of_general() {
    let window = window();
    let screen = cli::parse(["--screen".into(), "forum".into()])
        .expect("valid screen")
        .expect("screen requested");
    navigation::show(&window, screen);
    assert!(window.global::<generated::NavState>().get_show_forum());
    assert_eq!(
        window
            .global::<generated::NavState>()
            .get_active_channel_id(),
        "forum"
    );
    assert_eq!(
        window
            .global::<generated::NavState>()
            .get_active_channel_name(),
        "ideas-and-feedback"
    );
}

#[test]
fn cli_voice_selects_its_room_instead_of_general() {
    let window = window();
    let screen = cli::parse(["--screen".into(), "voice".into()])
        .expect("valid screen")
        .expect("screen requested");
    navigation::show(&window, screen);
    assert!(window.global::<generated::NavState>().get_show_voice());
    assert!(
        window
            .global::<generated::VoiceState>()
            .get_voice_connected()
    );
    assert_eq!(
        window
            .global::<generated::NavState>()
            .get_active_channel_id(),
        "lounge"
    );
    assert_eq!(
        window
            .global::<generated::NavState>()
            .get_active_channel_name(),
        "Lounge"
    );
}

#[test]
fn reopening_voice_preserves_the_selected_room() {
    let window = window();
    window
        .global::<generated::NavState>()
        .invoke_channel_selected("workshop".into());
    window
        .global::<generated::NavState>()
        .invoke_show_voice_view();
    assert_eq!(
        window
            .global::<generated::NavState>()
            .get_active_channel_id(),
        "workshop"
    );
    assert_eq!(
        window
            .global::<generated::NavState>()
            .get_active_channel_name(),
        "Workshop"
    );
    assert_eq!(
        window
            .global::<generated::VoiceState>()
            .get_voice_channel_name(),
        "Workshop"
    );
}

#[test]
fn leaving_voice_returns_to_a_text_channel() {
    let window = window();
    window
        .global::<generated::NavState>()
        .invoke_channel_selected("workshop".into());
    window
        .global::<generated::VoiceState>()
        .invoke_leave_voice();
    assert!(window.global::<generated::NavState>().get_show_chat());
    assert!(
        !window
            .global::<generated::VoiceState>()
            .get_voice_connected()
    );
    assert_eq!(
        window
            .global::<generated::NavState>()
            .get_active_channel_id(),
        "general"
    );
    assert_eq!(
        window
            .global::<generated::NavState>()
            .get_active_channel_name(),
        "general"
    );
}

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
