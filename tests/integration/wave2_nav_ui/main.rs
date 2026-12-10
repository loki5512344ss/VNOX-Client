use std::fs;

fn source(path: &str) -> String {
    fs::read_to_string(format!(
        "{}/src/ui/slint/{path}",
        env!("CARGO_MANIFEST_DIR")
    ))
    .unwrap()
}

#[test]
fn wave2_connected_disconnect_is_only_in_node_switcher() {
    for path in ["nav/sidebar/sidebar.slint", "nav/rail/server-rail.slint"] {
        assert!(
            !source(path).contains("SessionState.disconnect()"),
            "{path}"
        );
    }
    assert!(source("nav/switcher/node-switcher.slint").contains("SessionState.disconnect()"));
}

#[test]
fn wave2_settings_offer_account_exit_and_keep_sounds_separate() {
    let settings = source("settings/settings-window.slint");
    assert!(!settings.contains("Back to the app"));
    // The menu footer offers the account exit next to the client version.
    assert!(settings.contains("SessionState.account-sign-out()"));
    assert!(settings.contains("active-tab == \"sounds\""));
    assert!(
        source("settings/pages/personal/identity-settings.slint")
            .contains("SessionState.account-sign-out()")
    );
    assert!(!source("dialogs/connect/connect-screen.slint").contains("account-sign-out()"));
}

#[test]
fn wave2_server_settings_do_not_duplicate_channel_management() {
    assert!(!source("dialogs/server/server-settings-dialog.slint").contains("for channel"));
    let sidebar = source("nav/sidebar/sidebar.slint");
    assert!(!sidebar.contains("root.rename()"));
    assert!(!sidebar.contains("root.remove()"));
}

#[test]
fn forum_uses_generic_composer_for_body_and_reply() {
    let forum = source("forum/forum-panel.slint");
    assert!(
        !forum.contains("ThemeEditor"),
        "forum must use the generic composer"
    );
    assert_eq!(forum.matches(":= Composer").count(), 2);
}

#[test]
fn chat_and_forum_share_the_common_composer_input() {
    let imports_shared_input = |text: &str| {
        text.split(';').any(|statement| {
            statement.contains("import {")
                && statement.contains("ComposerInput")
                && statement.contains("composer-input.slint")
        })
    };
    for path in [
        "chat/chat-panel.slint",
        "common/atoms/input/composer/composer.slint",
    ] {
        let text = source(path);
        assert!(
            imports_shared_input(&text),
            "{path} must import the shared ComposerInput editor"
        );
        let compact: String = text.chars().filter(|ch| !ch.is_whitespace()).collect();
        assert!(
            compact.contains("editor:=ComposerInput{"),
            "{path} must use ComposerInput for its editor"
        );
        assert!(
            !compact.contains("editor:=TextInput{"),
            "{path} must replace its raw TextInput editor"
        );
    }
    let shared = source("common/atoms/input/composer/composer-input.slint");
    let compact: String = shared.chars().filter(|ch| !ch.is_whitespace()).collect();
    assert!(compact.contains("exportcomponentComposerInputinheritsTextInput{"));
    let forum = source("forum/forum-panel.slint");
    assert!(forum.contains("composer/composer.slint"));
    assert_eq!(forum.matches(":= Composer").count(), 2);
    assert!(!forum.contains("ThemeEditor"));
}

#[test]
fn quick_switcher_uses_native_popup_focus_restoration() {
    let main = source("app/main-window.slint");
    assert!(main.contains("switcher-popup := PopupWindow"));
    assert!(!main.contains("if !SwitcherState.open { shortcuts.focus(); }"));
}
