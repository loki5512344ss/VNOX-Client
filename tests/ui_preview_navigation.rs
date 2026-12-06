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
    window.set_bookmarks(model(fixtures::bookmarks()));
    window.set_guilds(model(fixtures::guilds(0)));
    window.set_channels(model(fixtures::channels()));
    window.set_dm_conversations(model(fixtures::dms()));
    window.set_messages(model(fixtures::messages()));
    window.set_members(model(fixtures::members()));
    window.set_friends(model(fixtures::friends()));
    window.set_voice_members(model(fixtures::voice_members()));
    window.set_forum_topics(model(fixtures::topics()));
    window.set_active_channel_id("general".into());
    window.set_active_channel_name("general".into());
    window.set_voice_channel_name("Lounge".into());
    window.set_forum_channel_name("ideas-and-feedback".into());
    navigation::bind(&window);
    window
}

#[test]
fn friends_tabs_change_the_visible_selection() {
    let window = window();
    navigation::show(&window, cli::Screen::Home);
    window.set_friends_active_tab("all".into());
    for tab in ["online", "pending", "blocked", "all"] {
        window.invoke_friends_tab_changed(tab.into());
        assert_eq!(window.get_friends_active_tab(), tab);
        assert!(window.get_show_friends());
    }
}

#[test]
fn cli_forum_selects_its_channel_instead_of_general() {
    let window = window();
    let screen = cli::parse(["--screen".into(), "forum".into()])
        .expect("valid screen")
        .expect("screen requested");
    navigation::show(&window, screen);
    assert!(window.get_show_forum());
    assert_eq!(window.get_active_channel_id(), "forum");
    assert_eq!(window.get_active_channel_name(), "ideas-and-feedback");
}

#[test]
fn cli_voice_selects_its_room_instead_of_general() {
    let window = window();
    let screen = cli::parse(["--screen".into(), "voice".into()])
        .expect("valid screen")
        .expect("screen requested");
    navigation::show(&window, screen);
    assert!(window.get_show_voice());
    assert!(window.get_voice_connected());
    assert_eq!(window.get_active_channel_id(), "lounge");
    assert_eq!(window.get_active_channel_name(), "Lounge");
}

#[test]
fn reopening_voice_preserves_the_selected_room() {
    let window = window();
    window.invoke_channel_selected("workshop".into());
    window.invoke_show_voice_view();
    assert_eq!(window.get_active_channel_id(), "workshop");
    assert_eq!(window.get_active_channel_name(), "Workshop");
    assert_eq!(window.get_voice_channel_name(), "Workshop");
}

#[test]
fn leaving_voice_returns_to_a_text_channel() {
    let window = window();
    window.invoke_channel_selected("workshop".into());
    window.invoke_leave_voice();
    assert!(window.get_show_chat());
    assert!(!window.get_voice_connected());
    assert_eq!(window.get_active_channel_id(), "general");
    assert_eq!(window.get_active_channel_name(), "general");
}
