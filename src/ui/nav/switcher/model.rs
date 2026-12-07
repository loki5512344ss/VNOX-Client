use super::{SwitchCandidate, SwitchTarget};
use crate::ui::{i18n, state::UiState};

pub(crate) fn candidates(ui: &UiState) -> Vec<SwitchCandidate> {
    let mut items = Vec::new();
    for channel in &ui.channels {
        if !matches!(channel.kind.as_str(), "text" | "forum" | "voice") {
            continue;
        }
        let context = channel
            .guild_id
            .as_ref()
            .and_then(|id| ui.guilds.iter().find(|g| &g.guild_id == id))
            .map(|g| g.name.clone())
            .unwrap_or_else(|| match &ui.conn {
                crate::ui::state::ConnState::Connected { node_name, .. } => node_name.clone(),
                _ => String::new(),
            });
        let target = if channel.kind == "voice" {
            SwitchTarget::Voice {
                guild_id: channel.guild_id.clone(),
                channel_id: channel.id.clone(),
            }
        } else {
            SwitchTarget::Channel {
                guild_id: channel.guild_id.clone(),
                channel_id: channel.id.clone(),
            }
        };
        items.push(SwitchCandidate {
            key: format!("channel:{}", channel.id),
            label: channel.name.clone(),
            context,
            target,
        });
    }
    for dm in &ui.dm_conversations {
        items.push(SwitchCandidate {
            key: format!("dm:{}", dm.dm_id),
            label: crate::ui::home::display::names::account_name(ui, &dm.other_account_id),
            context: i18n::text("Direct messages"),
            target: SwitchTarget::Dm(dm.dm_id.clone()),
        });
    }
    let mut accounts = std::collections::BTreeSet::new();
    accounts.extend(ui.friends.iter().map(|friend| friend.user_id.clone()));
    accounts.extend(
        ui.member_profiles
            .values()
            .map(|profile| profile.0.clone())
            .filter(|id| !id.is_empty()),
    );
    if let Some(own) = &ui.central_account {
        accounts.remove(&own.user_id);
    }
    for account in accounts {
        if ui
            .dm_conversations
            .iter()
            .any(|dm| dm.other_account_id == account)
        {
            continue;
        }
        items.push(SwitchCandidate {
            key: format!("person:{account}"),
            label: crate::ui::home::display::names::account_name(ui, &account),
            context: i18n::text("People"),
            target: SwitchTarget::Person(account),
        });
    }
    for (key, label, target) in [
        ("friends", "Friends", SwitchTarget::Friends),
        ("settings", "Settings", SwitchTarget::Settings),
        (
            "connect",
            "Connect to another node…",
            SwitchTarget::ConnectNode,
        ),
    ] {
        items.push(SwitchCandidate {
            key: key.into(),
            label: i18n::text(label),
            context: String::new(),
            target,
        });
    }
    items
}
