use crate::ui::state::UiState;
use slint::{Model, ModelRc, SharedString, VecModel};
use std::rc::Rc;

pub(in crate::ui) fn presence_label(status: &str) -> String {
    crate::ui::i18n::text(match status.to_ascii_lowercase().as_str() {
        "online" => "Online",
        "idle" | "away" => "Idle",
        "dnd" | "busy" => "Do not disturb",
        "pending" => "Pending",
        _ => "Offline",
    })
}

/// Presence dot variant for the avatar.
pub(in crate::ui) fn presence_key(status: &str) -> &'static str {
    match status.to_ascii_lowercase().as_str() {
        "online" => "online",
        "idle" | "away" => "idle",
        "dnd" | "busy" => "dnd",
        _ => "offline",
    }
}

pub(in crate::ui) fn replace_model<T: Clone + PartialEq + 'static>(
    current: ModelRc<T>,
    items: Vec<T>,
    set: impl FnOnce(ModelRc<T>),
) {
    if !current.iter().eq(items.iter().cloned()) {
        set(Rc::new(VecModel::from(items)).into());
    }
}

pub(in crate::ui) fn initials(name: &str) -> SharedString {
    name.chars().take(2).collect::<String>().into()
}

pub(in crate::ui) fn profile_avatar(
    state: &UiState,
    device: &str,
    own_device: &str,
) -> slint::Image {
    state
        .avatar_path_for(device, own_device)
        .as_deref()
        .map(crate::ui::avatar::central::image)
        .unwrap_or_default()
}

pub(in crate::ui) fn account_avatar(state: &UiState, account: &str) -> slint::Image {
    profile_avatar(state, account, "")
}
