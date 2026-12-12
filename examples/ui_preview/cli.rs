//! Arguments for the standalone, offline UI preview.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Screen {
    Connect,
    Home,
    #[default]
    Chat,
    Dm,
    Voice,
    Forum,
    Settings,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Options {
    pub screen: Screen,
    pub theme: String,
    pub style: String,
    pub size: (u32, u32),
    /// Fixture variant: one person is sharing their screen in the voice room.
    pub share: bool,
    /// Settings opened on the appearance page instead of the audio one.
    pub appearance: bool,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            screen: Screen::default(),
            theme: "black".into(),
            style: "minimal".into(),
            size: (1280, 800),
            share: false,
            appearance: false,
        }
    }
}

pub const HELP: &str = "Usage: ui_preview [--screen connect|home|chat|dm|voice|voice-share|forum|settings|appearance] [--theme <id>] [--style minimal|modern] [--size 1280x800|1000x700]\nOffline mock UI; no account, network, audio, or profile access.";

pub fn parse(args: impl IntoIterator<Item = String>) -> Result<Option<Options>, String> {
    let mut options = Options::default();
    let mut seen_screen = false;
    let mut seen_theme = false;
    let mut seen_style = false;
    let mut seen_size = false;
    let mut args = args.into_iter();
    while let Some(flag) = args.next() {
        match flag.as_str() {
            "--help" | "-h" => return Ok(None),
            "--screen" => {
                if seen_screen {
                    return Err(format!("duplicate --screen\n{HELP}"));
                }
                seen_screen = true;
                options.screen = match next(&mut args, "--screen")?.as_str() {
                    "connect" => Screen::Connect,
                    "home" => Screen::Home,
                    "chat" => Screen::Chat,
                    "dm" => Screen::Dm,
                    "voice" => Screen::Voice,
                    "voice-share" => {
                        options.share = true;
                        Screen::Voice
                    }
                    "forum" => Screen::Forum,
                    "settings" => Screen::Settings,
                    "appearance" => {
                        options.appearance = true;
                        Screen::Settings
                    }
                    name => return Err(format!("unknown preview screen: {name}\n{HELP}")),
                };
            }
            "--theme" => {
                if seen_theme {
                    return Err(format!("duplicate --theme\n{HELP}"));
                }
                seen_theme = true;
                let theme = next(&mut args, "--theme")?;
                if theme == "custom" {
                    return Err(format!("--theme requires a built-in id\n{HELP}"));
                }
                options.theme = theme;
            }
            "--style" => {
                if seen_style {
                    return Err(format!("duplicate --style\n{HELP}"));
                }
                seen_style = true;
                options.style = match next(&mut args, "--style")?.as_str() {
                    style @ ("minimal" | "modern") => style.to_owned(),
                    style => return Err(format!("unknown interface style: {style}\n{HELP}")),
                };
            }
            "--size" => {
                if seen_size {
                    return Err(format!("duplicate --size\n{HELP}"));
                }
                seen_size = true;
                options.size = match next(&mut args, "--size")?.as_str() {
                    "1280x800" => (1280, 800),
                    "1000x700" => (1000, 700),
                    size => return Err(format!("unsupported preview size: {size}\n{HELP}")),
                };
            }
            other => return Err(format!("unknown preview argument: {other}\n{HELP}")),
        }
    }
    Ok(Some(options))
}

fn next(args: &mut impl Iterator<Item = String>, flag: &str) -> Result<String, String> {
    args.next()
        .ok_or_else(|| format!("{flag} requires a value\n{HELP}"))
}
