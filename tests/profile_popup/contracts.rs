//! Standalone UI contracts: rustc --test tests/profile_popup/contracts.rs.
const CARD: &str = include_str!("../../src/ui/slint/home/dialogs/person-card.slint");
const SHELL: &str = include_str!("../../src/ui/slint/app/shell.slint");
const MEMBERS: &str = include_str!("../../src/ui/slint/chat/details/members-panel.slint");
const MODEL: &str = include_str!("../../src/ui/home/model.rs");

#[test]
fn account_profile_uses_live_device_presence_and_translates_draft_feedback() {
    assert!(
        MODEL.contains("profile_device(state, account)"),
        "profile must not select an offline device by identifier alone"
    );
    assert!(MODEL.contains(".get(account)\n        .or_else(|| state.presences.get(device))"));
    let names = include_str!("../../src/ui/home/display/names.rs");
    assert!(names.contains("\"online\" => 0"));
    let binding = include_str!("../../src/app/bindings/home/mod.rs");
    assert!(binding.contains("crate::ui::i18n::text("));
    assert!(binding.contains(".map(ToString::to_string)"));
    assert!(!binding.contains("status_msg.as_deref()"));
    assert!(!MODEL.contains("friend.status"));
    let catalog = include_str!("../../translations/ru.json");
    assert!(catalog.contains("\"Review your combined draft before sending.\": \"Проверьте объединённый черновик перед отправкой.\""));
}

#[test]
fn inline_profile_submission_saves_authoritative_target_draft_before_send_or_close() {
    let send = CARD
        .split("function send()")
        .nth(1)
        .unwrap()
        .split("FocusScope")
        .next()
        .unwrap();
    assert!(
        send.contains("HomeState.submit-profile-message(HomeState.profile-id, root.draft)"),
        "inline text must be handed to an authoritative staging callback before closing"
    );
    assert!(!send.contains("ChatState.send-message"));
    let binding = include_str!("../../src/app/bindings/home/mod.rs");
    assert!(binding.contains("on_submit_profile_message"));
    assert!(
        binding.find("stage_profile_message(").unwrap()
            < binding.find("invoke_send_message(").unwrap()
    );
    let staging = include_str!("../../src/ui/home/display/start.rs");
    assert!(
        staging.find("start_local_dm(state, target)").unwrap()
            < staging.find("state.remember_draft(staged)").unwrap()
    );
    assert!(staging.contains("Not connected to a server. Your draft has been kept."));
    assert!(staging.contains("Review your combined draft before sending."));
}

#[test]
fn avatar_masks_use_actual_idle_and_interactive_surfaces() {
    let messages = include_str!("../../src/ui/slint/chat/messages/message-row.slint");
    let channels = include_str!("../../src/ui/slint/nav/sidebar/channel-row.slint");
    assert!(messages.contains("mask: root.avatar-backdrop"));
    assert!(messages.contains("Theme.bg-hover : Theme.bg-base"));
    assert!(channels.contains("mask: root.avatar-backdrop"));
    assert!(channels.contains("ring: root.avatar-backdrop"));
    assert!(channels.contains("Theme.bg-hover : Theme.bg-surface"));
    let badge = include_str!("../../src/ui/slint/nav/rail/node-badge.slint");
    assert!(badge.contains("mask: button.background"));
    assert!(badge.contains("button.background == transparent ? root.mask : button.background"));
    assert!(!messages.contains("mask: root.background"));
    assert!(!channels.contains("mask: root.background"));
}

#[test]
fn category_toggles_reconcile_keyed_rows_in_preview_and_production() {
    let preview = include_str!("../../examples/ui_preview/bindings/channels.rs");
    let production = include_str!("../../src/ui/nav/model.rs");
    assert!(
        preview.contains("channels_model::sync"),
        "preview must preserve the category component instead of replacing its model"
    );
    assert!(
        production.contains("channels_model::sync"),
        "production must also preserve focused category rows on collapse"
    );
}

#[test]
fn category_memory_survives_preview_navigation_and_production_sync() {
    let screen = include_str!("../../examples/ui_preview/navigation/screen.rs");
    let switcher = include_str!("../../examples/ui_preview/bindings/switcher/memory.rs");
    let toggle = include_str!("../../examples/ui_preview/bindings/channels.rs");
    let production = include_str!("../../src/ui/dialogs/server/channels/model.rs");
    // View switches only change the displayed destination, never reset category rows.
    assert!(!screen.contains("set_channels("));
    assert!(!switcher.contains("set_channels("));
    assert!(toggle.contains("Rc::new(RefCell::new(HashSet::<String>::new()))"));
    assert!(production.contains("collapsed: ui.collapsed_categories.contains(&channel.id)"));
}

#[test]
fn overlapping_profile_avatar_mask_matches_banner_and_body_at_the_seam() {
    let avatar = CARD
        .split("AvatarView {")
        .nth(1)
        .unwrap()
        .split('}')
        .next()
        .unwrap();
    let mask = avatar
        .split("mask:")
        .nth(1)
        .unwrap()
        .split(';')
        .next()
        .unwrap();
    assert!(
        mask.contains("@linear-gradient(180deg"),
        "overlapping avatar needs a split backdrop, not a solid body-colored square"
    );
    let length = |source: &str, field: &str| -> f64 {
        source
            .split(field)
            .nth(1)
            .unwrap()
            .split("px")
            .next()
            .unwrap()
            .trim()
            .parse()
            .unwrap()
    };
    let banner_height: f64 = CARD
        .split("Rectangle { height:")
        .nth(1)
        .unwrap()
        .split("px")
        .next()
        .unwrap()
        .trim()
        .parse()
        .unwrap();
    let seam = (banner_height - length(avatar, "y:")) / length(avatar, "height:");
    let stops: Vec<f64> = mask
        .split('%')
        .take(4)
        .map(|part| part.split_whitespace().last().unwrap().parse().unwrap())
        .collect();
    assert_eq!(stops.len(), 4);
    assert_eq!(stops[0], 0.0);
    assert!((stops[1] / 100.0 - seam).abs() < 0.000001);
    assert!((stops[2] / 100.0 - seam).abs() < 0.000001);
    assert_eq!(stops[3], 100.0);
    assert_eq!(mask.matches("HomeState.profile-banner").count(), 2);
    assert_eq!(mask.matches("Theme.bg-elevated").count(), 2);
}

#[test]
fn profile_has_one_shell_popup_clamped_to_click_anchor() {
    assert!(SHELL.contains("profile-anchor-x"));
    assert!(SHELL.contains("Math.clamp"));
    assert!(SHELL.contains("close-on-click-outside"));
    assert!(!CARD.contains("#00000080"));
    assert!(!CARD.contains("(parent.width - self.width) / 2"));
}

#[test]
fn profile_exposes_known_presence_voice_and_inline_dm_actions() {
    for contract in [
        "PresenceDot",
        "profile-banner",
        "profile-custom-status",
        "profile-voice-name",
        "Message for {}",
        "HomeState.submit-profile-message",
        "HomeState.set-blocked",
        "ChatState.input-edited",
    ] {
        assert!(CARD.contains(contract), "missing {contract}");
    }
    assert!(MODEL.contains("custom_status"));
    assert!(MODEL.contains("olm_key_changes"));
    assert!(!CARD.contains("Verified"));
}

#[test]
fn member_list_groups_presence_and_dims_offline_people() {
    for contract in [
        "Online — {}",
        "Offline — {}",
        "PresenceDot",
        "filter-members",
        "opacity:",
    ] {
        assert!(MEMBERS.contains(contract), "missing {contract}");
    }
}

#[test]
fn every_person_source_supplies_an_absolute_click_anchor() {
    for source in [
        include_str!("../../src/ui/slint/chat/details/members-panel.slint"),
        include_str!("../../src/ui/slint/chat/messages/message-row.slint"),
        include_str!("../../src/ui/slint/home/friends/friends-panel.slint"),
        include_str!("../../src/ui/slint/voice/room/voice-panel.slint"),
    ] {
        assert!(source.contains("HomeState.open-profile("));
        assert!(source.contains("absolute-position"));
    }
}
