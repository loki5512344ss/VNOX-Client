#[path = "../../../examples/ui_preview/cli.rs"]
mod cli;

fn parse(args: &[&str]) -> Result<Option<cli::Screen>, String> {
    cli::parse(args.iter().map(|arg| (*arg).to_owned()))
}

#[test]
fn accepts_all_screens_and_defaults_to_chat() {
    assert_eq!(parse(&[]), Ok(Some(cli::Screen::Chat)));
    for (name, screen) in [
        ("connect", cli::Screen::Connect),
        ("home", cli::Screen::Home),
        ("chat", cli::Screen::Chat),
        ("dm", cli::Screen::Dm),
        ("voice", cli::Screen::Voice),
        ("forum", cli::Screen::Forum),
        ("settings", cli::Screen::Settings),
    ] {
        assert_eq!(parse(&["--screen", name]), Ok(Some(screen)));
    }
}

#[test]
fn rejects_missing_unknown_and_duplicate_arguments() {
    for args in [
        &["--screen"][..],
        &["--screen", "unknown"],
        &["--unknown"],
        &["--screen", "chat", "--screen", "home"],
        &["chat"],
    ] {
        assert!(parse(args).is_err(), "accepted {args:?}");
    }
}

#[test]
fn help_does_not_require_a_window() {
    assert_eq!(parse(&["--help"]), Ok(None));
    assert_eq!(parse(&["-h"]), Ok(None));
    assert!(cli::HELP.contains("--screen"));
}
