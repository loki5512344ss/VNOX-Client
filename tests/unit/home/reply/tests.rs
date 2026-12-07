use super::{ACCOUNT, FIRST, OWN, ready_ui};
use crate::ui::home::{model::prepare_reply, olm::process_olm_event};
use crate::ui::state::ChatMessage;

#[test]
fn wave2_channel_reply_resolves_active_history_and_display_name() {
    let mut ui = ready_ui();
    ui.select_text_channel("general".into());
    ui.user_names.insert("author-device".into(), "Локи".into());
    ui.messages.insert(
        "general".into(),
        vec![ChatMessage {
            message_id: FIRST.into(),
            sender_id: "author-device".into(),
            content: "Содержимое сообщения".into(),
            timestamp: 0,
            edited: false,
            reactions: Default::default(),
            reply_to: None,
        }],
    );
    prepare_reply(&mut ui, FIRST);
    assert_eq!(ui.replying_to_message.as_deref(), Some(FIRST));
    assert_eq!(ui.replying_to_sender, "Локи");
    assert_eq!(ui.replying_to_content, "Содержимое сообщения");
}

#[test]
fn wave2_dm_reply_uses_account_name_and_leaves_draft_untouched() {
    let mut ui = ready_ui();
    ui.user_names.insert(ACCOUNT.into(), "Миша".into());
    process_olm_event(
        &mut ui,
        &vnox_client::proto::types::NetEvent::OlmMessage {
            session_id: "current".into(),
            message: vnox_client::crypto::store::OlmMessage {
                message_id: FIRST.into(),
                sender_account_id: ACCOUNT.into(),
                recipient_account_id: OWN.into(),
                sender_device_id: "bb".repeat(32),
                recipient_device_id: "aa".repeat(32),
                content: "Текст для цитаты".into(),
                timestamp: 1,
            },
        },
    );
    prepare_reply(&mut ui, FIRST);
    assert_eq!(ui.replying_to_message.as_deref(), Some(FIRST));
    assert_eq!(ui.replying_to_sender, "Миша");
    assert_eq!(ui.replying_to_content, "Текст для цитаты");
    assert_eq!(ui.chat_input, "secret draft");
}
