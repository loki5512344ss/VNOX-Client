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

pub const HELP: &str = "Usage: ui_preview [--screen connect|home|chat|dm|voice|forum|settings]\nOffline mock UI; no account, network, audio, or profile access.";

pub fn parse(args: impl IntoIterator<Item = String>) -> Result<Option<Screen>, String> {
    let args: Vec<_> = args.into_iter().collect();
    match args.as_slice() {
        [] => Ok(Some(Screen::default())),
        [help] if help == "--help" || help == "-h" => Ok(None),
        [flag, name] if flag == "--screen" => match name.as_str() {
            "connect" => Ok(Some(Screen::Connect)),
            "home" => Ok(Some(Screen::Home)),
            "chat" => Ok(Some(Screen::Chat)),
            "dm" => Ok(Some(Screen::Dm)),
            "voice" => Ok(Some(Screen::Voice)),
            "forum" => Ok(Some(Screen::Forum)),
            "settings" => Ok(Some(Screen::Settings)),
            _ => Err(format!("unknown preview screen: {name}\n{HELP}")),
        },
        _ => Err(HELP.to_owned()),
    }
}
