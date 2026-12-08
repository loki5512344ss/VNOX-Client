//! Offline-only Home affordances for real pointer/keyboard acceptance.
use crate::generated::{ChatState, HomeState};
use slint::{ComponentHandle, Model};

pub fn bind(window: &crate::MainWindow) {
    let weak = window.as_weak();
    window
        .global::<HomeState>()
        .on_submit_profile_message(move |target, text| {
            let Some(window) = weak.upgrade() else {
                return false;
            };
            if text.trim().is_empty() {
                return false;
            }
            window.global::<HomeState>().invoke_start_dm(target);
            let chat = window.global::<ChatState>();
            chat.set_input_text(text.clone());
            chat.invoke_input_edited(text.clone());
            chat.invoke_send_message("".into(), text);
            true
        });
    let home = window.global::<HomeState>();
    home.on_filter_members(|members, group| {
        let mut members: Vec<_> = members
            .iter()
            .filter(|member| {
                let bucket = crate::member_groups::bucket(member);
                bucket == group.as_str()
            })
            .collect();
        members.sort_by_key(|member| member.nickname.to_lowercase());
        crate::model(members)
    });
    home.on_member_groups(|members| {
        let members: Vec<_> = members.iter().collect();
        crate::model(
            crate::member_groups::groups(&members)
                .into_iter()
                .map(slint::SharedString::from)
                .collect(),
        )
    });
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
    let weak = window.as_weak();
    home.on_set_blocked(move |id, blocked| {
        let Some(w) = weak.upgrade() else {
            return;
        };
        let home = w.global::<HomeState>();
        let mut users: Vec<_> = home
            .get_blocked_users()
            .iter()
            .filter(|user| user != &id)
            .collect();
        let mut accounts: Vec<_> = home
            .get_blocked_accounts()
            .iter()
            .filter(|person| person.user_id != id)
            .collect();
        if blocked {
            users.push(id.clone());
            if let Some(person) = crate::fixtures::friends()
                .into_iter()
                .find(|person| person.user_id == id)
            {
                accounts.push(person);
            }
        }
        home.set_blocked_users(crate::model(users));
        home.set_blocked_accounts(crate::model(accounts));
    });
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
        let known = person.is_some();
        home.set_profile_name(id.clone());
        home.set_profile_initials("?".into());
        home.set_profile_avatar(slint::Image::default());
        home.set_profile_has_avatar(false);
        home.set_profile_status("".into());
        home.set_profile_presence("".into());
        if let Some(person) = person {
            let fallback = crate::fixtures::palette::initials_color(person.nickname.as_str());
            let pixels = person
                .avatar
                .to_rgba8()
                .map(|buffer| {
                    buffer
                        .as_slice()
                        .iter()
                        .map(|p| [p.r, p.g, p.b, p.a])
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default();
            let seed = crate::fixtures::palette::dominant_color(&pixels, fallback);
            let rgb = crate::fixtures::palette::tile_color(seed, false);
            home.set_profile_banner(slint::Color::from_rgb_u8(rgb[0], rgb[1], rgb[2]));
            home.set_profile_presence(person.status);
            home.set_profile_name(person.nickname);
            home.set_profile_initials(person.avatar_text);
            home.set_profile_avatar(person.avatar);
            home.set_profile_has_avatar(person.has_avatar);
            home.set_profile_status(person.status_label);
        }
        home.set_profile_id(id.clone());
        home.set_profile_is_friend(known);
        home.set_profile_dm_available(known);
        home.set_profile_is_own(
            crate::fixtures::members()
                .iter()
                .any(|person| person.user_id == id && person.is_own),
        );
        home.set_profile_blocked(home.get_blocked_users().iter().any(|user| user == id));
        home.set_profile_custom_status("".into());
        home.set_profile_key_warning("".into());
        let voice = crate::fixtures::channels().into_iter().find(|channel| {
            channel.kind == "voice"
                && channel
                    .voice_members
                    .iter()
                    .any(|member| member.user_id == id)
        });
        home.set_profile_voice_id(
            voice
                .as_ref()
                .map(|c| c.channel_id.clone())
                .unwrap_or_default(),
        );
        home.set_profile_voice_name(voice.map(|c| c.name).unwrap_or_default());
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
