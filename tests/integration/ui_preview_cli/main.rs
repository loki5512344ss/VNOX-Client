#[path = "../../../examples/ui_preview/cli.rs"]
mod cli;

fn parse(args: &[&str]) -> Result<Option<cli::Options>, String> {
    cli::parse(args.iter().map(|arg| (*arg).to_owned()))
}

#[test]
fn accepts_all_screens_and_defaults_to_chat() {
    assert_eq!(parse(&[]).unwrap().unwrap(), cli::Options::default());
    for (name, screen) in [
        ("connect", cli::Screen::Connect),
        ("home", cli::Screen::Home),
        ("chat", cli::Screen::Chat),
        ("dm", cli::Screen::Dm),
        ("voice", cli::Screen::Voice),
        ("forum", cli::Screen::Forum),
        ("settings", cli::Screen::Settings),
    ] {
        let options = parse(&["--screen", name]).unwrap().unwrap();
        assert_eq!(options.screen, screen);
    }
}

#[test]
fn appearance_screen_opens_settings_on_that_page() {
    let options = parse(&["--screen", "appearance"]).unwrap().unwrap();
    assert_eq!(options.screen, cli::Screen::Settings);
    assert!(options.appearance);
}

#[test]
fn theme_and_style_apply_to_the_preview() {
    let options = parse(&[
        "--screen", "settings", "--theme", "mist", "--style", "modern",
    ])
    .unwrap()
    .unwrap();
    assert_eq!(options.screen, cli::Screen::Settings);
    assert_eq!(options.theme, "mist");
    assert_eq!(options.style, "modern");

    let options = parse(&["--style", "minimal", "--theme", "black"])
        .unwrap()
        .unwrap();
    assert_eq!(options.style, "minimal");
    assert_eq!(options.theme, "black");
}

#[test]
fn rejects_missing_unknown_and_duplicate_arguments() {
    for args in [
        &["--screen"][..],
        &["--screen", "unknown"],
        &["--unknown"],
        &["--screen", "chat", "--screen", "home"],
        &["--theme"],
        &["--theme", "black", "--theme", "light"],
        &["--style"],
        &["--style", "fancy"],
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
    assert!(cli::HELP.contains("--theme"));
    assert!(cli::HELP.contains("--style"));
}
