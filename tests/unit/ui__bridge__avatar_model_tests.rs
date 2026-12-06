#[test]
fn empty_avatars_do_not_replace_unchanged_message_and_member_models() {
    let message = super::MessageItem::default();
    assert!(super::same_message(
        &message,
        &super::MessageItem::default()
    ));
    let member = crate::ui::slint::MemberItem::default();
    assert!(crate::ui::chat::models::members::same_member(
        &member,
        &crate::ui::slint::MemberItem::default()
    ));
    let changed = crate::ui::slint::MemberItem {
        has_avatar: true,
        ..Default::default()
    };
    assert!(!crate::ui::chat::models::members::same_member(
        &member, &changed
    ));
}
