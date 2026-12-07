//! Model-to-view boundary guards; behavioral coverage lives in channel admin unit tests.
#[test]
fn sidebar_renders_members_from_each_channel_instead_of_current_room() {
    let sidebar = include_str!("../../../src/ui/slint/nav/sidebar/sidebar.slint");
    assert!(sidebar.contains("for member in ch.voice-members"));
    assert!(!sidebar.contains("for member in VoiceState.voice-members"));
}

#[test]
fn channel_model_carries_known_members_into_the_view() {
    let types = include_str!("../../../src/ui/slint/common/types/structs.slint");
    assert!(types.contains("voice-members: [MemberItem]"));
}

#[test]
fn voice_revocation_reaches_the_membership_cleanup_boundary() {
    let pump = include_str!("../../../src/ui/platform/update/pump/mod.rs");
    assert!(pump.contains("state.ui.revoke_voice_room(&channel_id)"));
}
