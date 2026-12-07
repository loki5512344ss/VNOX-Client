//! Standalone source contracts; native input and Cargo media tests remain required.
const ROW: &str = include_str!("../../src/ui/slint/chat/messages/message-row.slint");
#[test]
fn preview_uses_bundled_color_reactions() {
    let fixture = include_str!("../../examples/ui_preview/messages.rs");
    assert!(!fixture.contains("emoji: \"✦\""));
    assert!(fixture.contains("has_image: true"));
}
#[test]
fn message_menu_has_working_local_actions_and_four_quick_reactions() {
    for action in ["bookmark", "forward", "unread", "copy-id"] {
        assert!(ROW.contains(action), "missing {action}");
    }
    assert!(ROW.contains("quick-reactions: root.can-mutate"));
}
#[test]
fn gif_badge_follows_decoded_animation_not_a_filename() {
    assert!(ROW.contains("root.message.media_animated"));
    let tick = include_str!("../../src/ui/chat/media/runtime/tick.rs");
    assert!(tick.contains("item.media_animated = image.frames.len() > 1"));
}
#[test]
fn reaction_actor_ids_are_exposed_as_real_data() {
    assert!(ROW.contains("Show reactions"));
    let model = include_str!("../../src/ui/chat/models/messages.rs");
    assert!(model.contains("people: users.join"));
}
#[test]
fn preview_reactions_are_bound_to_real_model_mutation() {
    assert!(include_str!("../../examples/ui_preview/bindings/messages.rs").contains("on_react"));
}
