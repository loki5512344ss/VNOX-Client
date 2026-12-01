#[test]
fn empty_avatars_do_not_replace_unchanged_message_and_member_models() {
    let message = super::MessageItem::default();
    assert!(super::same_message(
        &message,
        &super::MessageItem::default()
    ));
    let member = super::MemberItem::default();
    assert!(super::same_member(&member, &super::MemberItem::default()));
    let changed = super::MemberItem {
        has_avatar: true,
        ..Default::default()
    };
    assert!(!super::same_member(&member, &changed));
}
