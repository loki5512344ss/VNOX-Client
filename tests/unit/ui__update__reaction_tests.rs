
use super::{ChatMessage, NetCommand, UiState, reaction_command};

fn message_with(reactions: &[(&str, &[&str])]) -> ChatMessage {
    ChatMessage {
        message_id: "m1".into(),
        sender_id: "other".into(),
        content: "hi".into(),
        timestamp: 0,
        edited: false,
        reactions: reactions
            .iter()
            .map(|(emoji, users)| {
                (
                    (*emoji).to_string(),
                    users.iter().map(|u| (*u).to_string()).collect(),
                )
            })
            .collect(),
        reply_to: None,
    }
}

#[test]
fn clicking_a_reaction_toggles_the_local_users_vote() {
    let mut ui = UiState::default();
    ui.messages.insert(
        "ch".into(),
        vec![message_with(&[("👍", &["me", "x"]), ("🔥", &["x"])])],
    );
    let command = |emoji: &str| reaction_command(&ui, "me", "ch".into(), "m1".into(), emoji.into());
    assert!(matches!(command("👍"), NetCommand::ReactionRemove { .. }));
    assert!(matches!(command("🔥"), NetCommand::ReactionAdd { .. }));
    assert!(matches!(command("😀"), NetCommand::ReactionAdd { .. }));
}
