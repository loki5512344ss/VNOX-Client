use crate::proto::types::NetEvent;
use std::time::{Duration, Instant};

/// Connection feedback observes lifecycle events only, never generic UI status strings.
#[derive(Clone, Debug, Default)]
pub struct FeedbackState {
    kind: &'static str,
    attempt: u32,
    reason: String,
    deadline: Option<Instant>,
}

impl FeedbackState {
    pub(crate) fn observe(&mut self, event: &NetEvent, now: Instant) {
        match event {
            NetEvent::Connected { restored, .. } => {
                *self = Self::default();
                if *restored {
                    self.kind = "restored";
                    self.deadline = Some(now + Duration::from_secs(2));
                }
            }
            NetEvent::Disconnected { reason, will_retry } => {
                self.kind = if *will_retry {
                    "offline"
                } else if reason == "disconnected" {
                    ""
                } else {
                    "rejected"
                };
                self.reason = reason.to_string();
                self.deadline = None;
            }
            NetEvent::Reconnecting {
                attempt,
                delay_secs,
            } => {
                self.kind = "reconnecting";
                self.attempt = *attempt;
                self.deadline = Some(now + Duration::from_secs(*delay_secs));
            }
            _ => {}
        }
    }

    pub(crate) fn presentation(&self, now: Instant) -> (&'static str, String) {
        use crate::ui::i18n;
        if self.kind == "restored" && self.deadline.is_some_and(|deadline| now >= deadline) {
            return ("", String::new());
        }
        let text = match self.kind {
            "restored" => i18n::text("Connection restored"),
            "reconnecting" => i18n::format(
                "Reconnecting in {seconds}s (attempt {attempt})",
                &[
                    (
                        "seconds",
                        self.deadline
                            .map_or(0, |d| {
                                d.saturating_duration_since(now).as_secs().saturating_add(1)
                            })
                            .to_string(),
                    ),
                    ("attempt", self.attempt.to_string()),
                ],
            ),
            "offline" => i18n::text("No connection to the node."),
            "rejected" => i18n::format(
                "Node connection failed: {reason}",
                &[("reason", self.reason.clone())],
            ),
            _ => String::new(),
        };
        (self.kind, text)
    }
}
