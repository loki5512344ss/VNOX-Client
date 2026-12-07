#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum SwitchTarget {
    Channel {
        guild_id: Option<String>,
        channel_id: String,
    },
    Voice {
        guild_id: Option<String>,
        channel_id: String,
    },
    Dm(String),
    Person(String),
    Friends,
    Settings,
    ConnectNode,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SwitchCandidate {
    pub key: String,
    pub label: String,
    pub context: String,
    pub target: SwitchTarget,
}

impl SwitchCandidate {
    pub(crate) fn icon(&self) -> &'static str {
        match self.target {
            SwitchTarget::Channel { .. } => "hash",
            SwitchTarget::Voice { .. } => "volume-2",
            SwitchTarget::Dm(_) | SwitchTarget::Person(_) => "at-sign",
            SwitchTarget::Friends => "users",
            SwitchTarget::Settings => "settings",
            SwitchTarget::ConnectNode => "log-out",
        }
    }
}
