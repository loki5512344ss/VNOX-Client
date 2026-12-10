#[test]
fn member_presence_dot_is_anchored_to_avatar_and_panel_surface() {
    let members = include_str!("../../../src/ui/slint/chat/details/members-panel.slint");
    assert!(members.contains("y: Theme.member-avatar - 10px"));
    assert!(members.contains("width: Theme.member-avatar; height: Theme.member-avatar;"));
    assert!(members.contains("x: Theme.member-avatar - 10px"));
    assert!(members.contains("Theme.row-surface-hover : Theme.bg-surface"));
}

#[test]
fn docked_members_have_style_insets_and_labels_scale() {
    let chat = include_str!("../../../src/ui/slint/chat/chat-panel.slint");
    assert!(chat.contains("y: Theme.members-inset"));
    assert!(chat.contains("height: parent.height - 2 * Theme.members-inset"));
    let connect = include_str!("../../../src/ui/slint/dialogs/connect/connect-screen.slint");
    assert!(connect.contains("text-size: Theme.text-md"));
    let message = include_str!("../../../src/ui/slint/chat/messages/message-row.slint");
    assert!(message.contains("text-size: Theme.text-sm; height: 26px"));
}

#[test]
fn modern_shell_omits_dividers_from_layout() {
    let shell = include_str!("../../../src/ui/slint/app/shell.slint");
    assert_eq!(
        shell
            .matches("if Theme.panel-divider > 0px : Rectangle")
            .count(),
        2
    );
}

#[test]
fn node_focus_is_drawn_after_the_avatar() {
    let badge = include_str!("../../../src/ui/slint/nav/rail/node-badge.slint");
    let avatar = badge.find("AvatarView {").unwrap();
    let focus = badge
        .find("if node-action.focused : Rectangle")
        .expect("focus outline");
    assert!(focus > avatar);
}

#[test]
fn unlock_keeps_its_input_and_button_metrics() {
    let unlock = include_str!("../../../src/ui/slint/dialogs/auth/unlock-window.slint");
    assert!(unlock.contains("height: 38px"));
    assert!(unlock.contains("text-weight: 400"));
}

#[test]
fn user_panel_presence_ring_matches_its_style_surface() {
    let panel = include_str!("../../../src/ui/slint/nav/sidebar/user-panel.slint");
    assert!(panel.contains("ring: Theme.user-panel-fill"));
}

#[test]
fn device_arrows_are_only_shown_for_hover_or_keyboard_focus() {
    let device_button =
        include_str!("../../../src/ui/slint/common/atoms/input/devices/audio-device-button.slint");
    assert!(device_button.contains("has-hover || main.focused"));
    assert!(device_button.contains("arrow.focused"));
}

#[test]
fn modern_and_minimal_styles_share_specified_layout_metrics() {
    let theme = include_str!("../../../src/ui/slint/common/theme/theme.slint");
    for token in [
        "header-height",
        "row-height",
        "row-pad",
        "selected-fill",
        "member-row",
        "members-inset",
        "message-avatar",
        "message-hover-inset",
        "composer-min",
        "rail-item",
        "tile-radius",
        "dock-radius",
        "popup-radius",
        "section-card-fill",
    ] {
        assert!(theme.contains(token), "missing style token {token}");
    }
    assert!(theme.contains("#18181b"));
    assert!(theme.contains("#0f0f11"));
}

#[test]
fn avatars_clip_to_a_whole_pixel_circle() {
    let view = include_str!("../../../src/ui/slint/common/avatar/avatar-view.slint");
    assert!(view.contains("clip: true"));
    assert!(view.contains("Math.round("));
    let voice = include_str!("../../../src/ui/slint/voice/room/voice-panel.slint");
    assert!(
        voice.contains(
            "Math.round(Math.max(56px, Math.min(128px, root.height * 0.42)) / 2px) * 2px"
        )
    );
}
