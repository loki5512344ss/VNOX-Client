// Rust cannot expand a macro into individual enum variants. Assemble the single
// public event enum here so connection and feature declarations retain their API.
macro_rules! network_events {
    ($($features:tt)*) => {
        #[derive(Debug, Clone)]
        pub enum NetEvent {
            OlmSendFailed {
                session_id: String,
                recipient_account_id: String,
                message_id: String,
                reason: crate::proto::types::OlmSendFailure,
            },
            OlmSendState {
                session_id: String,
                recipient_account_id: String,
                message_id: String,
                state: crate::proto::types::OlmDeliveryState,
            },
            OlmIdentityChanged {
                session_id: String,
                expected: crate::proto::devices::PublicDevice,
                replacement: crate::proto::devices::PublicDevice,
            },
            OlmTrustResult {
                session_id: String,
                device: crate::proto::devices::PublicDevice,
                accepted: bool,
            },
            OlmSendRejected {
                session_id: String,
                message_id: String,
            },
            OlmReady {
                session_id: String,
                account_id: String,
            },
            OlmUnavailable {
                session_id: String,
            },
            OlmMessage {
                session_id: String,
                message: crate::crypto::store::OlmMessage,
            },
            OlmWarning {
                session_id: String,
                message: String,
            },
            DeviceResult(crate::proto::devices::DeviceResult),
            ToDeviceResult(crate::proto::devices::ToDeviceResult),
            OpaqueBlobResult(crate::proto::devices::OpaqueBlobResult),
            MediaSessionResult(
                std::result::Result<crate::proto::v5::MediaSession, crate::proto::v5::Error>,
            ),
            ForumResult(Box<crate::proto::types::ForumResult>),
            ForumChanged(Box<crate::proto::types::ForumChanged>),
            /// A local profile refresh/activity warning; it is not a gateway join refusal.
            ProfileWarning {
                message: String,
                rejected_join: Option<String>,
            },
            ProfileUpdated(crate::proto::types::ProfileUpdated),
            /// Central enrollment must be approved again; retries cannot repair it.
            AccountRequired,
            /// Result of a pre-auth `InviteBind` against an embedded Central node.
            InviteResult {
                address: String,
                outcome: std::result::Result<
                    crate::net::invite::InviteOutcome,
                    crate::net::invite::InviteError,
                >,
            },
            AttachmentResult(crate::proto::types::AttachmentResult),
            VoiceRevoked {
                channel_id: String,
            },
            MediaEvent(crate::proto::types::MediaEvent),
            WebhookResult(WebhookManagementResult),
            WebhookList(crate::proto::types::WebhookListResult),
            WebhookError(crate::proto::types::WebhookErrorResult),
            NodeSettingsResult {
                session_id: String,
                result: crate::proto::types::NodeSettingsResult,
            },
            Connected {
                /// Canonical trust key of the transport that completed this handshake.
                gateway: String,
                session_id: String,
                node_name: String,
                restored: bool,
                private_mode: bool,
                node_admin: bool,
                node_settings: bool,
                channel_structure: bool,
                forums: bool,
                device_delivery: bool,
                embedded_central: bool,
            },
            Disconnected {
                reason: String,
                will_retry: bool,
            },
            /// The user has to decide about a server certificate (first use or changed fingerprint).
            TrustProblem(crate::net::trust::TrustProblem),
            Reconnecting {
                attempt: u32,
                delay_secs: u64,
            },
            $($features)*
        }
    };
}
pub(super) use network_events;
