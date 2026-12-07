pub(in crate::ui) mod members;
pub(in crate::ui) mod messages;
use crate::ui::slint as local_types;
pub(crate) use members::groups::{bucket as member_bucket, groups as member_groups};
mod local_actions;

/// Install native message callbacks; preview windows use the same bindings.
pub fn wire(
    window: &crate::ui::slint::MainWindow,
    current_draft: impl Fn() -> slint::SharedString + 'static,
) {
    local_actions::wire(window, current_draft);
    use slint::ComponentHandle;
    let chat = window.global::<crate::ui::slint::ChatState>();
    chat.on_dm_quote(|content| {
        super::behavior::split_dm_quote(&content)
            .map_or("", |(quote, _)| quote)
            .into()
    });
    chat.on_dm_body(|content| {
        super::behavior::split_dm_quote(&content)
            .map_or(content.as_str(), |(_, body)| body)
            .into()
    });
    chat.on_message_menu_actions(|actions| {
        use slint::Model;
        std::rc::Rc::new(slint::VecModel::from(
            actions
                .iter()
                .filter(|a| !a.text.is_empty())
                .collect::<Vec<_>>(),
        ))
        .into()
    });
    chat.on_message_actions(|own, dm, selection, enabled| {
        let a = super::behavior::message_actions(own, dm, selection, enabled);
        crate::ui::slint::MessageActions {
            copy_text: a.copy_text,
            copy_selected: a.copy_selected,
            reply: a.reply,
            react: a.react,
            edit: a.edit,
            delete: a.delete,
        }
    });
    chat.on_message_copy_text(|original, anchor, cursor| {
        let start = usize::try_from(anchor.min(cursor)).unwrap_or_default();
        let end = usize::try_from(anchor.max(cursor)).unwrap_or_default();
        super::behavior::copy_text(&original, original.get(start..end).unwrap_or_default()).into()
    });
    chat.on_open_message_link(|uri| {
        let Ok(url) = reqwest::Url::parse(&uri) else {
            return;
        };
        if url.scheme() != "https" || url.host_str().is_none() {
            return;
        }
        #[cfg(target_os = "windows")]
        let result = std::process::Command::new("rundll32.exe")
            .args(["url.dll,FileProtocolHandler", url.as_str()])
            .spawn();
        #[cfg(target_os = "macos")]
        let result = std::process::Command::new("open").arg(url.as_str()).spawn();
        #[cfg(not(any(target_os = "windows", target_os = "macos")))]
        let result = std::process::Command::new("xdg-open")
            .arg(url.as_str())
            .spawn();
        if let Err(error) = result {
            tracing::warn!(%error, "could not open message link");
        }
    });
}
