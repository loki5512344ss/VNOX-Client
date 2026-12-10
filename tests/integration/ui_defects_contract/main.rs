//! Source contracts for the layout and icon defects fixed in the interface pass.
use std::fs;
use std::path::{Path, PathBuf};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).to_path_buf()
}

fn read(path: &str) -> String {
    fs::read_to_string(root().join(path)).unwrap_or_else(|error| panic!("{path}: {error}"))
}

fn files(dir: &Path, extension: &str, out: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).expect("read_dir") {
        let path = entry.expect("entry").path();
        if path.is_dir() {
            files(&path, extension, out);
        } else if path.extension().is_some_and(|value| value == extension) {
            out.push(path);
        }
    }
}

fn slint_files() -> Vec<PathBuf> {
    let mut out = Vec::new();
    files(&root().join("src/ui/slint"), "slint", &mut out);
    out
}

#[test]
fn panels_butt_together_in_both_styles() {
    let theme = read("src/ui/slint/common/theme/theme.slint");
    for token in [
        "panel-gap: 0px;",
        "panel-divider: 1px;",
        "header-height: 48px;",
        "members-inset: 0px;",
        "members-radius: 0px;",
        "user-panel-inset: 0px;",
        "user-panel-radius: 0px;",
        "header-line: line-soft;",
        "section-card-fill: transparent;",
    ] {
        assert!(theme.contains(token), "theme token {token}");
    }
    let shell = read("src/ui/slint/app/shell.slint");
    assert!(shell.contains("border-top-left-radius: Theme.sheet-radius"));
    assert!(!shell.contains("card-edge"));
    let sidebar = read("src/ui/slint/nav/sidebar/sidebar.slint");
    assert!(!sidebar.contains("card-edge") && !sidebar.contains("panel-radius"));
}

#[test]
fn server_header_shares_the_content_header_line() {
    let sidebar = read("src/ui/slint/nav/sidebar/sidebar.slint");
    assert!(sidebar.contains("ServerHeader {"));
    let header = read("src/ui/slint/nav/sidebar/server-header.slint");
    assert!(header.contains("height: Theme.header-height"));
    assert!(header.contains("padding-left: 16px"));
    assert!(header.contains("font-size: Theme.text-body"));
    assert!(header.contains("rotation:"));
    assert!(header.contains("animate rotation"));
}

#[test]
fn bands_use_compact_heights() {
    let sidebar = read("src/ui/slint/nav/sidebar/sidebar.slint");
    assert!(sidebar.contains("padding-top: 8px; padding-bottom: 4px;"));
    assert!(sidebar.contains("height: 32px;"));
    let settings = read("src/ui/slint/settings/settings-window.slint");
    assert!(settings.contains("height: 64px;"));
    let voice = read("src/ui/slint/voice/room/voice-panel.slint");
    assert!(voice.contains("padding-top: 12px;"));
}

#[test]
fn user_panel_keeps_the_name_readable() {
    let panel = read("src/ui/slint/nav/sidebar/user-panel.slint");
    assert!(panel.contains("padding-left: 8px; padding-right: 6px; spacing: 8px;"));
    assert!(panel.contains("spacing: 0;"));
    assert!(panel.contains("Tooltip { TipBubble"));
    assert!(!panel.contains("width: 32px"));
    let device = read("src/ui/slint/common/atoms/input/devices/audio-device-button.slint");
    assert!(device.contains("width: Theme.control-size"));
    assert!(!device.contains("44px"));
    let theme = read("src/ui/slint/common/theme/theme.slint");
    assert!(theme.contains("control-size: 28px;"));
}

#[test]
fn icons_use_three_sizes_and_one_stroke() {
    let theme = read("src/ui/slint/common/theme/theme.slint");
    assert!(theme.contains("icon-sm: 16px;"));
    assert!(theme.contains("icon-md: 20px;"));
    assert!(theme.contains("icon-lg: 24px;"));
    let symbol = read("src/ui/slint/common/atoms/display/symbol.slint");
    assert!(symbol.contains("Math.round("));
    let mut icons = Vec::new();
    files(&root().join("src/ui/slint/assets/icons"), "svg", &mut icons);
    assert!(!icons.is_empty());
    for icon in icons {
        let svg = fs::read_to_string(&icon).expect("svg");
        assert!(
            !svg.contains("stroke-width=\"2\""),
            "{} must use the shared 1.75 stroke",
            icon.display()
        );
    }
    for file in slint_files() {
        let text = fs::read_to_string(&file).expect("slint");
        for line in text.lines().filter(|line| line.contains("Symbol {")) {
            for key in ["width: ", "height: "] {
                let Some(start) = line.find(key) else {
                    continue;
                };
                let value: String = line[start + key.len()..]
                    .chars()
                    .take_while(|c| c.is_ascii_digit())
                    .collect();
                let after = &line[start + key.len() + value.len()..];
                if !value.is_empty() && after.starts_with("px") {
                    assert!(
                        ["16", "20", "24"].contains(&value.as_str()),
                        "{}: icon size {value}px is not a token: {line}",
                        file.display()
                    );
                }
            }
        }
    }
}

#[test]
fn screen_sharing_list_is_conditional_and_free_of_the_old_wording() {
    let types = read("src/ui/slint/common/types/structs.slint");
    assert!(types.contains("struct BroadcastItem { id: string, user_id: string, name: string }"));
    let voice = read("src/ui/slint/voice/room/voice-panel.slint");
    assert!(voice.contains(
        "if VoiceState.broadcasts.length > 0 || VoiceState.broadcast-error != \"\" : BroadcastList"
    ));
    assert!(voice.contains("stream.user_id == root.member.user_id"));
    assert!(voice.contains("@tr(\"Screen\")"));
    let list = read("src/ui/slint/voice/room/broadcast-list.slint");
    assert!(list.contains("@tr(\"Watch\")") && list.contains("@tr(\"Sharing screen\")"));
    assert!(list.contains("height: 36px"));
    for file in slint_files() {
        let text = fs::read_to_string(&file).expect("slint").to_lowercase();
        for part in text.split("@tr(\"").skip(1) {
            let message = part.split('"').next().unwrap_or_default();
            assert!(
                !message.contains("broadcast"),
                "{}: {message}",
                file.display()
            );
        }
    }
    for catalog in [
        "translations/ru/LC_MESSAGES/vnox-client.po",
        "translations/en/LC_MESSAGES/vnox-client.po",
        "translations/ru.json",
    ] {
        let text = read(catalog).to_lowercase();
        assert!(!text.contains("трансляц"), "{catalog}");
        assert!(!text.contains("broadcast"), "{catalog}");
    }
}

#[test]
fn dock_status_is_composed_from_data() {
    let voice = read("src/ui/slint/voice/room/voice-panel.slint");
    assert!(voice.contains("@tr(\"{} is speaking\""));
    assert!(!voice.contains("activity-banner"));
    let preview = read("examples/ui_preview.rs");
    assert!(!preview.contains("mock voice session"));
}

#[test]
fn settings_navigation_keeps_one_weight_and_ink() {
    let settings = read("src/ui/slint/settings/settings-window.slint");
    assert!(!settings.contains("root.active ? 600"));
    assert!(settings.contains("width: 3px; height: 16px"));
    assert!(!settings.contains("SessionState.account-name"));
    assert!(settings.contains("SessionState.account-sign-out()"));
    assert!(settings.contains("UpdateUi.installed-version"));
}

#[test]
fn rail_badges_are_told_apart_by_colour_shape_and_divider() {
    let badge = read("src/ui/slint/nav/rail/node-badge.slint");
    assert!(badge.contains("Theme.name-color(root.name)"));
    assert!(badge.contains("root.active ? 12px : Theme.rail-item / 2"));
    let avatar = read("src/ui/slint/common/avatar/avatar-view.slint");
    assert!(avatar.contains("in property <length> corner-radius"));
    let rail = read("src/ui/slint/nav/rail/server-rail.slint");
    assert_eq!(
        rail.matches("Rectangle { width: 24px; height: 1px;")
            .count(),
        2
    );
}
