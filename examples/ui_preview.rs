//! Existing Slint UI driven exclusively by deterministic, in-memory mock data.
//! Run `cargo run --example ui_preview -- --screen chat` (or `--help`).
#[path = "ui_preview/cli.rs"]
mod cli;
#[path = "ui_preview/fixtures.rs"]
mod fixtures;
#[path = "ui_preview/navigation.rs"]
mod navigation;

// Slint emits internal unwrap/panic/todo calls; exceptions cover generated code only.
#[allow(clippy::unwrap_used, clippy::panic, clippy::todo)]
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
    window.set_account_authenticated(true);
    window.set_account_name("alex.preview".into());
    window.set_profile_display_name("Alex Morgan".into());
    window.set_profile_initials("AM".into());
    window.set_username("Alex Morgan".into());
    window.set_own_initials("AM".into());
    window.set_user_status("Exploring the offline preview".into());
    window.set_identity_pubkey("preview-only • no real identity loaded".into());
    window.set_bookmarks(model(fixtures::bookmarks()));
    window.set_guilds(model(fixtures::guilds(0)));
    window.set_channels(model(fixtures::channels()));
    window.set_dm_conversations(model(fixtures::dms()));
    window.set_messages(model(fixtures::messages()));
    window.set_members(model(fixtures::members()));
    window.set_friends(model(fixtures::friends()));
    window.set_friends_active_tab("all".into());
    window.set_friends_online_count(5);
    window.set_voice_members(model(fixtures::voice_members()));
    window.set_forum_topics(model(fixtures::topics()));
    window.set_forum_replies(model(fixtures::messages().into_iter().take(3).collect()));
    window.set_forum_supported(true);
    window.set_forum_channel_name("ideas-and-feedback".into());
    window.set_voice_channel_name("Lounge".into());
    window.set_activity_banner("Maya is speaking • mock voice session".into());
    window.set_mic_enabled(true);
    window.set_input_devices(model(vec!["Preview microphone (simulated)".into()]));
    window.set_output_devices(model(vec!["Preview headphones (simulated)".into()]));
    window.set_voice_input_device("Preview microphone (simulated)".into());
    window.set_voice_output_device("Preview headphones (simulated)".into());
    window.set_noise_suppress_available(true);
    window.set_noise_suppress(true);
    window.set_volume(78.0);
    window.set_voice_bitrate(64.0);
    window.set_active_tab("audio".into());
    window.set_address_input("community.example:7600".into());
    window.set_active_channel_name("general".into());
    window.set_active_channel_id("general".into());
    window.set_active_guild_idx(0);
    navigation::show(&window, screen);
    navigation::bind(&window);
    window.run()?;
    Ok(())
}
