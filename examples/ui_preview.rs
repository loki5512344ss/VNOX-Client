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
use fixtures::palette as tile_palette;
use fixtures::round as avatar_round;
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

// The main crate exposes these modules only inside its binary. Reuse the real
// appearance implementation by giving it the same paths it expects.
#[path = "../src/ui/appearance/mod.rs"]
#[allow(
    unused_imports,
    dead_code,
    reason = "the preview reuses only the appearance parts it renders"
)]
mod appearance_impl;

mod ui {
    pub(crate) use crate::appearance_impl as appearance;

    pub mod i18n {
        pub fn text(message: &str) -> String {
            message.to_owned()
        }

        pub fn format(template: &str, values: &[(&str, String)]) -> String {
            values
                .iter()
                .fold(template.to_owned(), |text, (key, value)| {
                    text.replace(&format!("{{{key}}}"), value)
                })
        }
    }

    pub mod slint {
        pub use crate::generated::*;
    }
}

// The appearance bindings name the app state only to read and store preferences.
#[derive(Default)]
#[allow(dead_code, reason = "kept only for the included appearance bindings")]
struct AppState {
    ui: PreviewUi,
}

#[derive(Default)]
#[allow(dead_code, reason = "kept only for the included appearance bindings")]
struct PreviewUi {
    appearance: ui::appearance::AppearancePreferences,
}

struct PreviewHost(std::cell::RefCell<ui::appearance::AppearancePreferences>);

impl ui::appearance::bindings::AppearanceHost for PreviewHost {
    fn appearance(&self) -> ui::appearance::AppearancePreferences {
        self.0.borrow().clone()
    }

    fn store_appearance(&self, prefs: ui::appearance::AppearancePreferences) {
        *self.0.borrow_mut() = prefs;
    }

    // The preview reads theme files only from an explicitly given directory.
    fn theme_dir(&self) -> Option<std::path::PathBuf> {
        std::env::var_os("VNOX_PREVIEW_THEME_DIR").map(Into::into)
    }
}

fn model<T: Clone + 'static>(rows: Vec<T>) -> ModelRc<T> {
    std::rc::Rc::new(VecModel::from(rows)).into()
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let Some(options) = cli::parse(std::env::args().skip(1))? else {
        println!("{}", cli::HELP);
        return Ok(());
    };
    let screen = options.screen;
    let options_share = options.share;
    let settings_tab = if options.appearance {
        "appearance"
    } else {
        "audio"
    };
    vnox_client::fonts::initialize()?;
    let window = MainWindow::new()?;
    window
        .window()
        .set_size(slint::PhysicalSize::new(options.size.0, options.size.1));
    let mut prefs = ui::appearance::AppearancePreferences {
        mode: options.theme.clone(),
        style: options.style,
        ..ui::appearance::AppearancePreferences::default()
    };
    if let Ok(spec) = prefs.resolve() {
        prefs.custom_css = spec.to_css();
    }
    let host = std::rc::Rc::new(PreviewHost(std::cell::RefCell::new(prefs)));
    ui::appearance::bindings::wire_host(&window, host, false);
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
        .set_speaker_name("Maya Chen".into());
    window
        .global::<generated::UpdateUi>()
        .set_installed_version(env!("CARGO_PKG_VERSION").into());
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
        .set_active_tab(settings_tab.into());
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
    if options_share {
        navigation::seed_screen_share(&window);
    }
    window.run()?;
    Ok(())
}
