mod exchange;
mod proof;
pub use exchange::{PROTOCOL_VERSION, run, run_with_proof};
pub(crate) use proof::validate_supplied_proof;

use crate::proto::v5::Capability;
use crate::proto::wire;

/// What the handshake learned about the server and the new session.
#[derive(Debug, Clone)]
pub struct Outcome {
    pub session_id: String,
    pub node_name: String,
    pub private_mode: bool,
    pub node_admin: bool,
    /// Capabilities actually enabled in the negotiated `Session.capabilities`.
    pub capabilities: Vec<Capability>,
    /// Legacy embedded-Central flag; v5 has no Capability value for it yet.
    pub embedded_central: bool,
    /// Lower-case hex Ed25519 identity of the server.
    pub server_identity: String,
}

impl Outcome {
    pub fn has(&self, capability: Capability) -> bool {
        self.capabilities.contains(&capability)
    }
    pub fn live_profiles(&self) -> bool {
        self.has(Capability::LiveProfiles)
    }
    pub fn node_settings(&self) -> bool {
        self.has(Capability::NodeSettings)
    }
    pub fn channel_structure(&self) -> bool {
        self.has(Capability::ChannelStructure)
    }
    pub fn forums(&self) -> bool {
        self.has(Capability::Forums)
    }
    pub fn device_delivery(&self) -> bool {
        self.has(Capability::DeviceDelivery)
    }
    pub fn livekit_voice(&self) -> bool {
        self.has(Capability::LivekitVoice)
    }

    /// Report supported optional features only when advertised by this gateway.
    pub fn client_features(&self) -> Option<wire::ClientFeatures> {
        (self.node_settings()
            || self.channel_structure()
            || self.forums()
            || self.device_delivery()
            || self.embedded_central)
            .then_some(wire::ClientFeatures {
                node_settings: self.node_settings(),
                channel_structure: self.channel_structure(),
                forums: self.forums(),
                lnex_phase1: self.device_delivery(),
                embedded_central: self.embedded_central,
            })
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/net/handshake/tests/mod.rs"]
mod tests;

#[cfg(test)]
#[path = "../../../tests/unit/net/handshake/capability_tests.rs"]
mod capability_tests;
