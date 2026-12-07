use crate::ui::state::UiState;

/// Prefer a live device, then current-channel membership, with deterministic ties.
pub(in crate::ui) fn profile_device<'a>(state: &'a UiState, account: &'a str) -> &'a str {
    let channel = state
        .channels
        .iter()
        .find(|channel| Some(&channel.id) == state.active_channel.as_ref());
    state
        .member_profiles
        .iter()
        .filter(|(_, profile)| profile.0 == account)
        .map(|(device, _)| device.as_str())
        .min_by_key(|device| {
            let rank = match state
                .presences
                .get(*device)
                .map(|p| p.status.as_str())
                .unwrap_or("")
            {
                "online" => 0,
                "idle" | "away" => 1,
                "dnd" | "busy" => 2,
                "offline" => 3,
                _ => 4,
            };
            (
                rank,
                !channel.is_some_and(|c| c.members.iter().any(|id| id.as_str() == *device)),
                *device,
            )
        })
        .unwrap_or(account)
}

/// Resolve an account without presenting a device identifier as a person's name.
pub(in crate::ui) fn account_name(state: &UiState, account: &str) -> String {
    if let Some(name) = state
        .user_names
        .get(account)
        .filter(|s| !s.trim().is_empty())
    {
        return name.clone();
    }
    if let Some(own) = &state.central_account
        && own.user_id == account
        && !own.display_name.trim().is_empty()
    {
        return own.display_name.clone();
    }
    let mut devices: Vec<_> = state.member_profiles.iter().collect();
    devices.sort_by_key(|(id, _)| *id);
    for (device, profile) in devices {
        if profile.0 == account
            && let Some(name) = state.user_names.get(device)
            && !name.trim().is_empty()
            && name != device
        {
            return name.clone();
        }
    }
    if let Some(friend) = state.friends.iter().find(|f| f.user_id == account)
        && !friend.nickname.trim().is_empty()
        && friend.nickname != account
    {
        return friend.nickname.clone();
    }
    let chars: Vec<_> = account.chars().collect();
    let short = if chars.len() > 8 {
        format!(
            "{}…{}",
            chars[..4].iter().collect::<String>(),
            chars[chars.len() - 4..].iter().collect::<String>()
        )
    } else {
        account.to_owned()
    };
    crate::ui::i18n::format("User {id}", &[("id", short)])
}
