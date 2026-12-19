//! LNEx v5 content group request, result, push and error mapping.
use super::Pending;
use crate::proto::{
    framing,
    types::{AttachmentResult, NetCommand, NetEvent},
    v5::{self, ClientFrame, Permission, client_frame::Body as Out, server_frame::Body as In},
};

mod features;
mod forum;
mod guilds;

fn permissions_wire(bits: Option<u64>) -> Vec<i32> {
    let bits = bits.unwrap_or(0);
    let mut values = Vec::new();
    for (bit, permission) in [
        (0, Permission::CreateInvite),
        (1, Permission::KickMembers),
        (2, Permission::BanMembers),
        (3, Permission::ManageChannels),
        (4, Permission::ManageRoles),
        (5, Permission::ManageGuild),
        (6, Permission::MessageSend),
        (7, Permission::MessageManage),
        (8, Permission::VoiceSpeak),
        (9, Permission::VoiceMute),
        (10, Permission::VoiceDeafen),
        (11, Permission::ManageWebhooks),
    ] {
        if bits & (1u64 << bit) != 0 {
            values.push(permission as i32);
        }
    }
    if bits & (1u64 << 63) != 0 {
        values.push(Permission::Administrator as i32);
    }
    values
}

fn attachment_error(kind: &Pending, message: String) -> Option<NetEvent> {
    let (id, channel, attachment) = match kind {
        Pending::UploadAttachment {
            request_id,
            channel_id,
        } => (request_id, channel_id, ""),
        Pending::FetchAttachment {
            request_id,
            channel_id,
            attachment_id,
        } => (request_id, channel_id, attachment_id.as_str()),
        _ => return None,
    };
    Some(NetEvent::AttachmentResult(AttachmentResult {
        request_id: id.clone(),
        channel_id: channel.clone(),
        attachment_id: attachment.into(),
        error: message,
        ..Default::default()
    }))
}

pub(super) fn command_body(command: &NetCommand) -> Option<(Out, Pending)> {
    guilds::command_body(command)
        .or_else(|| features::command_body(command))
        .or_else(|| forum::command_body(command))
}

pub(super) fn result_event(kind: &Pending, body: In) -> Option<Option<NetEvent>> {
    if guilds::owns(kind) {
        guilds::result_event(kind, body)
    } else if features::owns(kind) {
        features::result_event(kind, body)
    } else if forum::owns(kind) {
        forum::result_event(kind, body)
    } else {
        None
    }
}

pub(super) fn error_event(kind: &Pending, error: &v5::Error) -> Option<NetEvent> {
    features::error_event(kind, error).or_else(|| forum::error_event(kind, error))
}

pub(super) fn push_event(body: In) -> Option<NetEvent> {
    guilds::push_event(body.clone())
        .or_else(|| features::push_event(body.clone()))
        .or_else(|| forum::push_event(body))
}

pub async fn write_update_profile(
    stream: &mut (impl tokio::io::AsyncWrite + Unpin),
    seq: &mut u32,
    account_proof: Vec<u8>,
) -> anyhow::Result<()> {
    let request_id = framing::next_request_id(seq)?;
    framing::send_client_frame(
        stream,
        &ClientFrame {
            request_id,
            body: Some(Out::UpdateProfile(v5::UpdateProfile { account_proof })),
        },
    )
    .await
}
