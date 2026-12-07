use super::{ConnState, admin, open_menu, titles};

#[test]
fn global_text_channel_does_not_offer_unsupported_integrations() {
    let mut ui = admin();
    ui.node_admin = false;

    open_menu(&mut ui, false, "global", 12.0, 34.0);

    assert!(ui.channel_admin.menu.is_none());
}

#[test]
fn admin_global_text_channel_keeps_management_without_integrations() {
    let mut ui = admin();

    open_menu(&mut ui, false, "global", 1.0, 1.0);

    let actions = titles(&ui);
    for expected in ["text", "voice", "rename", "delete"] {
        assert!(
            actions.contains(&expected),
            "missing {expected}: {actions:?}"
        );
    }
    assert!(!actions.contains(&"integrations"));
}

#[test]
fn category_voice_and_missing_channel_menus_exclude_integrations() {
    for admin_role in [false, true] {
        for kind in ["category", "voice", "missing"] {
            let mut ui = admin();
            ui.node_admin = admin_role;
            ui.channels[0].kind = kind.into();
            let context = if kind == "missing" {
                "absent"
            } else {
                "global"
            };

            open_menu(&mut ui, false, context, 1.0, 1.0);

            assert!(
                !titles(&ui).contains(&"integrations"),
                "integrations exposed for {kind}, admin={admin_role}"
            );
        }
    }
}

#[test]
fn guild_text_channel_menu_exposes_integrations_without_global_management() {
    for admin_role in [false, true] {
        let mut ui = admin();
        ui.node_admin = admin_role;
        ui.active_guild_id = Some("guild".into());
        ui.channels[1].kind = "text".into();

        open_menu(&mut ui, false, "guild-channel", 1.0, 1.0);

        assert_eq!(titles(&ui), ["integrations"], "admin={admin_role}");
        assert_eq!(
            ui.channel_admin.menu.as_ref().unwrap().actions[0].icon,
            "webhook"
        );
        assert_eq!(
            ui.channel_admin.menu.as_ref().unwrap().context,
            "guild-channel"
        );
    }
}

#[test]
fn integrations_require_authenticated_connected_channel_browsing() {
    for blocked in ["unauthenticated", "disconnected", "dms"] {
        let mut ui = admin();
        match blocked {
            "unauthenticated" => ui.central_account = None,
            "disconnected" => ui.conn = ConnState::Disconnected,
            "dms" => ui.browsing_dms = true,
            _ => unreachable!(),
        }

        open_menu(&mut ui, false, "global", 1.0, 1.0);

        assert!(ui.channel_admin.menu.is_none(), "menu opened: {blocked}");
    }
}
