use crate::ui::state::UiState;
use vnox_client::net::NetHandle;
use vnox_client::proto::types::{NetEvent, PresenceInfo};
pub(in crate::ui) fn status_handle(ui: &mut UiState, _net: &NetHandle, event: NetEvent) {
    match event {
        NetEvent::LatencyUpdate { rtt_ms } => {
            ui.rtt_ms = Some(rtt_ms);
        }
        NetEvent::TypingStart {
            user_id,
            nickname,
            channel_id,
        } => {
            let entry = ui.typing_users.entry(channel_id).or_default();
            entry.retain(|(u, _)| u != &user_id);
            entry.push((nickname, std::time::Instant::now()));
        }
        NetEvent::PresenceSync { presences } => {
            for p in presences {
                ui.presences.insert(p.user_id.clone(), p);
            }
        }
        NetEvent::PresenceUpdated {
            user_id,
            status,
            custom_status,
            activity,
        } => {
            ui.presences.insert(
                user_id.clone(),
                PresenceInfo {
                    user_id,
                    status,
                    custom_status,
                    activity,
                    activity_text: None,
                },
            );
        }
        _ => {}
    }
}
