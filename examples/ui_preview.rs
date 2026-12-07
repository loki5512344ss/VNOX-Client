//! Existing Slint UI driven exclusively by deterministic, in-memory mock data.
//! Run `cargo run --example ui_preview -- --screen chat` (or `--help`).
#[path = "ui_preview/cli.rs"]
mod cli;
#[path = "ui_preview/fixtures.rs"]
mod fixtures;
#[path = "../src/ui/chat/models/members/groups.rs"]
mod member_groups;
#[path = "ui_preview/navigation/mod.rs"]
mod navigation;
use generated as tile_types;
#[path = "../src/ui/voice_background/mod.rs"]
mod voice_background;

// Slint emits internal unwrap/panic/todo calls; exceptions cover generated code only.
#[allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::todo,
    reason = "Slint generated code contains internal unwrap, panic, and todo calls."
)]
mod generated {
    slint::include_modules!();
}
use generated::{
    BookmarkItem, ChannelItem, DmItem, ForumTopicItem, FriendItem, GuildItem, MainWindow,
    MemberItem, MessageItem, ReactionItem, VoiceMemberItem,
};

use slint::{ComponentHandle, ModelRc, VecModel};

fn model<T: Clone + 'static>(rows: Vec<T>) -> ModelRc<T> {
    std::rc::Rc::new(VecModel::from(rows)).into()
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let Some(screen) = cli::parse(std::env::args().skip(1))? else {
        println!("{}", cli::HELP);
        return Ok(());
    };
    vnox_client::fonts::initialize()?;
    let window = MainWindow::new()?;
    // Native acceptance can opt into persistence inside its isolated HOME.
    let persist_background =
        std::env::var("VNOX_PREVIEW_PERSIST_BACKGROUND").is_ok_and(|value| value == "1");
    voice_background::wire(&window, persist_background);
    window
        .global::<generated::SessionState>()
        .set_own_avatar(fixtures::own_avatar());
    window
        .global::<generated::SessionState>()
        .set_has_avatar(true);
    window
        .global::<generated::SessionState>()
        .set_account_authenticated(true);
    window
        .global::<generated::SessionState>()
        .set_account_name("alex.preview".into());
    window
        .global::<generated::SessionState>()
        .set_profile_display_name("Alex Morgan".into());
    window
        .global::<generated::SessionState>()
        .set_profile_initials("AM".into());
    window
        .global::<generated::SessionState>()
        .set_username("Alex Morgan".into());
    window
        .global::<generated::SessionState>()
        .set_own_initials("AM".into());
    window
        .global::<generated::SessionState>()
        .set_user_status("Exploring the offline preview".into());
    window
        .global::<generated::SettingsState>()
        .set_identity_pubkey("preview-only • no real identity loaded".into());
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
        .global::<generated::HomeState>()
        .set_friends_active_tab("all".into());
    window
        .global::<generated::HomeState>()
        .set_friends_online_count(5);
    window
        .global::<generated::VoiceState>()
        .set_voice_members(model(fixtures::voice_members()));
    window
        .global::<generated::ChatState>()
        .set_forum_topics(model(fixtures::topics()));
    window
        .global::<generated::ChatState>()
        .set_forum_replies(model(fixtures::messages().into_iter().take(3).collect()));
    window
        .global::<generated::ChatState>()
        .set_forum_supported(true);
    window
        .global::<generated::ChatState>()
        .set_forum_channel_name("ideas-and-feedback".into());
    window
        .global::<generated::VoiceState>()
        .set_voice_channel_name("Lounge".into());
    window
        .global::<generated::VoiceState>()
        .set_activity_banner("Maya is speaking • mock voice session".into());
    window
        .global::<generated::VoiceState>()
        .set_mic_enabled(true);
    window
        .global::<generated::SettingsState>()
        .set_input_devices(model(vec!["Preview microphone (simulated)".into()]));
    window
        .global::<generated::SettingsState>()
        .set_output_devices(model(vec!["Preview headphones (simulated)".into()]));
    window
        .global::<generated::SettingsState>()
        .set_voice_input_device("Preview microphone (simulated)".into());
    window
        .global::<generated::SettingsState>()
        .set_voice_output_device("Preview headphones (simulated)".into());
    window
        .global::<generated::SettingsState>()
        .set_noise_suppress_available(true);
    window
        .global::<generated::SettingsState>()
        .set_noise_suppress(true);
    window.global::<generated::SettingsState>().set_volume(78.0);
    window
        .global::<generated::SettingsState>()
        .set_voice_bitrate(64.0);
    window
        .global::<generated::SettingsState>()
        .set_active_tab("audio".into());
    window
        .global::<generated::SessionState>()
        .set_address_input("community.example:7600".into());
    window
        .global::<generated::NavState>()
        .set_active_channel_name("general".into());
    window
        .global::<generated::NavState>()
        .set_active_channel_id("general".into());
    window
        .global::<generated::NavState>()
        .set_active_guild_idx(0);
    navigation::show(&window, screen);
    navigation::bind(&window);
    window.run()?;
    Ok(())
}
