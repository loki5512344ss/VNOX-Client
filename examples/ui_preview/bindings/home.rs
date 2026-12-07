//! Offline-only Home affordances for real pointer/keyboard acceptance.
use crate::generated::{ChatState, HomeState};
use slint::{ComponentHandle, Model};

pub fn bind(window: &crate::MainWindow) {
    let home = window.global::<HomeState>();
    home.set_own_account_id("00000000-0000-4000-8000-000000000001".into());
    home.set_dm_candidates(crate::model(crate::fixtures::friends()));
    home.on_filter_dm_candidates(|people, query| {
        let query = query.to_lowercase();
        crate::model(
            people
                .iter()
                .filter(|p| {
                    p.nickname.to_lowercase().contains(&query) || p.user_id.contains(query.as_str())
                })
                .collect(),
        )
    });
    home.on_member_account_id(|id| id);
    let clipboard = std::cell::RefCell::new(None::<arboard::Clipboard>);
    home.on_copy_id(move |id| {
        let mut slot = clipboard.borrow_mut();
        if slot.is_none() {
            *slot = arboard::Clipboard::new().ok();
        }
        if let Some(clipboard) = slot.as_mut() {
            let _ = clipboard.set_text(id.to_string());
        }
    });
    let weak = window.as_weak();
    home.on_open_new_dm(move || {
        if let Some(w) = weak.upgrade() {
            w.global::<HomeState>().set_dm_picker_open(true);
        }
    });
    let weak = window.as_weak();
    home.on_show_profile(move |id| {
        let Some(w) = weak.upgrade() else {
            return;
        };
        let home = w.global::<HomeState>();
        let person = crate::fixtures::friends()
            .into_iter()
            .find(|p| p.user_id == id);
        if let Some(person) = person {
            home.set_profile_name(person.nickname);
            home.set_profile_initials(person.avatar_text);
            home.set_profile_avatar(person.avatar);
            home.set_profile_has_avatar(person.has_avatar);
            home.set_profile_status(person.status_label);
        }
        home.set_profile_id(id);
        home.set_profile_is_friend(true);
        home.set_profile_dm_available(true);
    });
    let weak = window.as_weak();
    window.global::<ChatState>().on_reply_to_msg(move |id| {
        let Some(w) = weak.upgrade() else {
            return;
        };
        let chat = w.global::<ChatState>();
        if let Some(message) = chat.get_messages().iter().find(|m| m.message_id == id) {
            chat.set_replying_to_message(id);
            chat.set_replying_to_sender(message.sender_name);
            chat.set_replying_to_content(message.content);
        }
    });
    let weak = window.as_weak();
    window.global::<ChatState>().on_cancel_reply(move || {
        if let Some(w) = weak.upgrade() {
            w.global::<ChatState>().set_replying_to_message("".into());
        }
    });
    let chat = window.global::<ChatState>();
    chat.set_dm_partner_initials("MC".into());
    chat.set_dm_partner_presence("online".into());
    chat.set_dm_partner_status("Online".into());
    chat.set_dm_partner_id("person-1".into());
}
