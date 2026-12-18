//! LNEx v5 webhook, media, attachment, profile and node-settings bodies.
use super::Pending;
use crate::proto::{
    types::{
        AttachmentResult, MediaEvent, NetCommand, NetEvent, NodeSettingsRequest,
        NodeSettingsResult, WebhookErrorResult, WebhookInfo, WebhookListResult,
        WebhookManagementResult, WebhookOperation, WebhookRequest,
    },
    v5::{self, client_frame::Body as Out, server_frame::Body as In},
};

pub(super) fn direction_to_wire(value: &str) -> i32 {
    match value.trim().to_ascii_lowercase().as_str() {
        "incoming" => v5::WebhookDirection::Incoming as i32,
        "outgoing" => v5::WebhookDirection::Outgoing as i32,
        _ => v5::WebhookDirection::Unspecified as i32,
    }
}

pub(super) fn provider_to_wire(value: &str) -> i32 {
    match value.trim().to_ascii_lowercase().as_str() {
        "generic" => v5::WebhookProvider::Generic as i32,
        "github" => v5::WebhookProvider::Github as i32,
        _ => v5::WebhookProvider::Unspecified as i32,
    }
}

fn info_from_wire(info: v5::WebhookInfo) -> WebhookInfo {
    let direction = match v5::WebhookDirection::try_from(info.direction) {
        Ok(v5::WebhookDirection::Incoming) => "incoming",
        Ok(v5::WebhookDirection::Outgoing) => "outgoing",
        _ => "",
    };
    let provider = match v5::WebhookProvider::try_from(info.provider) {
        Ok(v5::WebhookProvider::Generic) => "generic",
        Ok(v5::WebhookProvider::Github) => "github",
        _ => "",
    };
    WebhookInfo {
        id: info.id,
        channel_id: info.channel_id,
        name: info.name,
        direction: direction.into(),
        provider: provider.into(),
        endpoint: info.endpoint,
        created_at: info.created_at,
        revoked: info.revoked,
        suspended_reason: info.suspended_reason,
    }
}

fn webhook_body(operation: WebhookOperation, request: &WebhookRequest) -> Out {
    match operation {
        WebhookOperation::Create => Out::CreateWebhook(v5::CreateWebhook {
            channel_id: request.channel_id.clone(),
            name: request.name.clone(),
            direction: direction_to_wire(&request.direction),
            provider: provider_to_wire(&request.provider),
            endpoint: request.endpoint.clone(),
        }),
        WebhookOperation::List => Out::ListWebhooks(v5::ListWebhooks {
            channel_id: request.channel_id.clone(),
        }),
        WebhookOperation::Rotate => Out::RotateWebhook(v5::RotateWebhook {
            id: request.id.clone(),
        }),
        WebhookOperation::Revoke => Out::RevokeWebhook(v5::RevokeWebhook {
            id: request.id.clone(),
        }),
    }
}

pub(super) fn command_body(command: &NetCommand) -> Option<(Out, Pending)> {
    use NetCommand as Cmd;
    let pair = match command {
        Cmd::Webhook { operation, request } => (
            webhook_body(*operation, request),
            Pending::Webhook {
                request_id: request.request_id.clone(),
            },
        ),
        Cmd::MediaControl(control) => (
            Out::ControlMedia(v5::ControlMedia {
                action: control.action as i32,
                channel_id: control.channel_id.clone(),
                share_id: control.share_id.clone(),
                target_session_id: control.target_session_id.clone(),
                body: control.body.clone(),
                mline_index: control.mline_index,
                application_audio: control.application_audio,
                microphone: control.microphone,
            }),
            Pending::ControlMedia,
        ),
        Cmd::AttachmentUpload {
            request_id,
            channel_id,
            data,
        } => (
            Out::UploadAttachment(v5::UploadAttachment {
                channel_id: channel_id.clone(),
                data: data.clone(),
            }),
            Pending::UploadAttachment {
                request_id: request_id.clone(),
                channel_id: channel_id.clone(),
            },
        ),
        Cmd::AttachmentFetch {
            request_id,
            channel_id,
            attachment_id,
        } => (
            Out::FetchAttachment(v5::FetchAttachment {
                channel_id: channel_id.clone(),
                attachment_id: attachment_id.clone(),
            }),
            Pending::FetchAttachment {
                request_id: request_id.clone(),
                channel_id: channel_id.clone(),
            },
        ),
        Cmd::NodeSettingsRequest(NodeSettingsRequest {
            request_id,
            update,
            display_name,
            description,
        }) => (
            Out::UpdateNodeSettings(v5::UpdateNodeSettings {
                update: *update,
                display_name: display_name.clone(),
                description: description.clone(),
            }),
            Pending::UpdateNodeSettings {
                request_id: request_id.clone(),
            },
        ),
        Cmd::Disconnect => (
            Out::Disconnect(v5::Disconnect {
                reason: "bye".into(),
            }),
            Pending::Disconnect,
        ),
        _ => return None,
    };
    Some(pair)
}

pub(super) fn owns(kind: &Pending) -> bool {
    matches!(
        kind,
        Pending::Webhook { .. }
            | Pending::ControlMedia
            | Pending::UploadAttachment { .. }
            | Pending::FetchAttachment { .. }
            | Pending::UpdateNodeSettings { .. }
            | Pending::Disconnect
    )
}

pub(super) fn error_event(kind: &Pending, error: &v5::Error) -> Option<NetEvent> {
    let code = error.code as u32;
    let message = error.message.clone();
    match kind {
        Pending::Webhook { request_id } => Some(NetEvent::WebhookError(WebhookErrorResult {
            request_id: request_id.clone(),
            code,
            message,
        })),
        Pending::UploadAttachment {
            request_id,
            channel_id,
        }
        | Pending::FetchAttachment {
            request_id,
            channel_id,
        } => Some(NetEvent::AttachmentResult(AttachmentResult {
            request_id: request_id.clone(),
            channel_id: channel_id.clone(),
            error: message,
            ..Default::default()
        })),
        Pending::UpdateNodeSettings { request_id } => Some(NetEvent::NodeSettingsResult {
            session_id: String::new(),
            result: NodeSettingsResult {
                request_id: request_id.clone(),
                error_code: code,
                error: message,
                ..Default::default()
            },
        }),
        _ => None,
    }
}

pub(super) fn result_event(kind: &Pending, body: In) -> Option<Option<NetEvent>> {
    match (kind, body) {
        (
            Pending::Webhook { request_id },
            In::ListWebhooksResult(v5::ListWebhooksResult { hooks }),
        ) => Some(Some(NetEvent::WebhookList(WebhookListResult {
            request_id: request_id.clone(),
            hooks: hooks.into_iter().map(info_from_wire).collect(),
        }))),
        (
            Pending::Webhook { request_id },
            In::CreateWebhookResult(v5::CreateWebhookResult { hook, secret }),
        )
        | (
            Pending::Webhook { request_id },
            In::RotateWebhookResult(v5::RotateWebhookResult { hook, secret }),
        ) => Some(Some(NetEvent::WebhookResult(WebhookManagementResult {
            request_id: request_id.clone(),
            hook: hook.map(info_from_wire),
            secret,
        }))),
        (
            Pending::Webhook { request_id },
            In::RevokeWebhookResult(v5::RevokeWebhookResult { hook }),
        ) => Some(Some(NetEvent::WebhookResult(WebhookManagementResult {
            request_id: request_id.clone(),
            hook: hook.map(info_from_wire),
            secret: String::new(),
        }))),
        (Pending::ControlMedia, In::ControlMediaResult(_)) | (Pending::Disconnect, _) => Some(None),
        (
            Pending::UploadAttachment {
                request_id,
                channel_id: _,
            },
            In::UploadAttachmentResult(result),
        ) => Some(Some(NetEvent::AttachmentResult(AttachmentResult {
            request_id: request_id.clone(),
            channel_id: result.channel_id,
            attachment_id: result.attachment_id,
            mime: result.mime,
            data: Vec::new(),
            error: String::new(),
        }))),
        (Pending::FetchAttachment { request_id, .. }, In::FetchAttachmentResult(result)) => {
            Some(Some(NetEvent::AttachmentResult(AttachmentResult {
                request_id: request_id.clone(),
                channel_id: result.channel_id,
                attachment_id: result.attachment_id,
                mime: result.mime,
                data: result.data,
                error: String::new(),
            })))
        }
        (Pending::UpdateNodeSettings { request_id }, In::UpdateNodeSettingsResult(result)) => {
            Some(Some(NetEvent::NodeSettingsResult {
                session_id: String::new(),
                result: NodeSettingsResult {
                    request_id: request_id.clone(),
                    display_name: result.display_name,
                    description: result.description,
                    error_code: 0,
                    error: String::new(),
                },
            }))
        }
        _ => None,
    }
}

pub(super) fn push_event(body: In) -> Option<NetEvent> {
    match body {
        In::MediaEvent(event) => Some(NetEvent::MediaEvent(MediaEvent {
            action: event.action as u32,
            channel_id: event.channel_id,
            share_id: event.share_id,
            target_session_id: event.target_session_id,
            body: event.body,
            mline_index: event.mline_index,
            application_audio: event.application_audio,
            microphone: event.microphone,
            sender_session_id: event.sender_session_id,
            publisher_user_id: event.publisher_user_id,
        })),
        In::ProfileUpdatedEvent(event) => Some(NetEvent::ProfileUpdated(event)),
        In::NodeSettingsUpdatedEvent(event) => Some(NetEvent::NodeSettingsResult {
            session_id: String::new(),
            result: NodeSettingsResult {
                request_id: String::new(),
                display_name: event.display_name,
                description: event.description,
                error_code: 0,
                error: String::new(),
            },
        }),
        _ => None,
    }
}
