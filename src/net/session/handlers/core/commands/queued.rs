use super::{Context, NetCommand, NetEvent, Result, profile};
use crate::proto::types::{AttachmentResult, ForumRequest};

pub(super) async fn handle(
    command: NetCommand,
    context: Context<'_, impl tokio::io::AsyncWrite + Unpin>,
) -> Result<bool> {
    let Context {
        identity,
        stream,
        seq,
        event_tx,
        channels,
        typed,
        negotiated,
        forums,
        refresh_profiles,
        profile_job,
        pending_profile_actions,
        last_profile_refresh,
        ..
    } = context;
    if let NetCommand::ForumRequest(request) = &command {
        if !forums {
            crate::net::features::forum::unsupported(request, event_tx).await;
            return Ok(false);
        }
        if !crate::net::features::forum::is_mutation(request) {
            if !typed
                .write_command(negotiated, stream, seq, &command, event_tx)
                .await?
            {
                anyhow::bail!("forum request must use a typed v5 body");
            }
            return Ok(false);
        }
    }
    let rejected_join = if let NetCommand::JoinChannel { channel_id } = &command {
        Some(channel_id.clone())
    } else {
        None
    };
    let upload = if let NetCommand::AttachmentUpload {
        request_id,
        channel_id,
        data,
    } = &command
    {
        if data.is_empty()
            || data.len() > 3 * 1024 * 1024
            || request_id.len() > 128
            || channel_id.len() > 128
        {
            let _ = event_tx
                .send(NetEvent::AttachmentResult(AttachmentResult {
                    request_id: request_id.clone(),
                    channel_id: channel_id.clone(),
                    error: "invalid image upload (maximum 3 MiB)".into(),
                    ..Default::default()
                }))
                .await;
            return Ok(false);
        }
        Some((request_id.clone(), channel_id.clone()))
    } else {
        None
    };
    let forum_request = if let NetCommand::ForumRequest(request) = &command {
        Some(ForumRequest {
            request_id: request.request_id.clone(),
            operation: request.operation,
            channel_id: request.channel_id.clone(),
            topic_id: request.topic_id.clone(),
            ..Default::default()
        })
    } else {
        None
    };
    if !profile::enqueue(pending_profile_actions, command) {
        if let Some(request) = forum_request {
            crate::net::features::forum::error(
                &request,
                "Too many pending profile actions; retry shortly",
                event_tx,
            )
            .await;
            return Ok(false);
        }
        if let Some((request_id, channel_id)) = upload {
            let _ = event_tx
                .send(NetEvent::AttachmentResult(AttachmentResult {
                    request_id,
                    channel_id,
                    error: "Too many pending profile actions; retry shortly".into(),
                    ..Default::default()
                }))
                .await;
        } else {
            let _ = event_tx
                .send(NetEvent::ProfileWarning {
                    message: "Too many pending profile actions; retry shortly".into(),
                    rejected_join,
                })
                .await;
        }
        return Ok(false);
    }
    if profile::due(refresh_profiles, *last_profile_refresh) {
        if profile_job.task.is_none() {
            profile_job.task = Some(profile::refresh(identity));
        }
    } else {
        profile::actions(
            stream,
            seq,
            channels,
            pending_profile_actions,
            typed,
            negotiated,
            event_tx,
        )
        .await?;
    }
    Ok(false)
}
