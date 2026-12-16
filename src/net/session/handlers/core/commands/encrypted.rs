use super::{Context, NetCommand, NetEvent, Result, drive_olm, reject_olm_send};
use crate::proto::types::{OlmDeliveryState, OlmSendFailure};

pub(super) async fn handle(
    command: NetCommand,
    context: Context<'_, impl tokio::io::AsyncWrite + Unpin>,
) -> Result<bool> {
    let Context {
        olm,
        session_id,
        stream,
        seq,
        event_tx,
        devices,
        negotiated,
        options,
        ..
    } = context;
    match command {
        NetCommand::OlmSend {
            recipient_account_id,
            message_id,
            content,
            timestamp,
        } => {
            if let Some(machine) = olm.as_mut() {
                match machine.send(
                    &recipient_account_id,
                    &message_id,
                    &content,
                    timestamp,
                    std::time::Instant::now(),
                ) {
                    Ok(actions) => {
                        let _ = event_tx
                            .send(NetEvent::OlmSendState {
                                session_id: session_id.into(),
                                recipient_account_id,
                                message_id,
                                state: OlmDeliveryState::Queued,
                            })
                            .await;
                        let mut writer = crate::net::dm::devices::Writer {
                            state: &mut *devices,
                            negotiated,
                            stream: &mut *stream,
                            seq: &mut *seq,
                            events: event_tx,
                        };
                        drive_olm(machine, Ok(actions), session_id, &mut writer, options).await?;
                    }
                    Err(error) => {
                        let reason = error
                            .downcast_ref::<OlmSendFailure>()
                            .copied()
                            .unwrap_or(OlmSendFailure::StorageUnavailable);
                        let _ = event_tx
                            .send(NetEvent::OlmSendFailed {
                                session_id: session_id.into(),
                                recipient_account_id,
                                message_id: message_id.clone(),
                                reason,
                            })
                            .await;
                        reject_olm_send(machine, &message_id, session_id, event_tx).await;
                    }
                }
            } else {
                let _ = event_tx
                    .send(NetEvent::OlmSendFailed {
                        session_id: session_id.into(),
                        recipient_account_id,
                        message_id: message_id.clone(),
                        reason: OlmSendFailure::NotReady,
                    })
                    .await;
                let _ = event_tx
                    .send(NetEvent::OlmSendRejected {
                        session_id: session_id.into(),
                        message_id,
                    })
                    .await;
            }
        }
        NetCommand::OlmTrustDevice {
            expected,
            replacement,
        } => {
            if let Some(machine) = olm.as_mut() {
                let actions = machine.trust_device(&expected, &replacement);
                let mut writer = crate::net::dm::devices::Writer {
                    state: &mut *devices,
                    negotiated,
                    stream: &mut *stream,
                    seq: &mut *seq,
                    events: event_tx,
                };
                drive_olm(machine, Ok(actions), session_id, &mut writer, options).await?;
            } else {
                let _ = event_tx
                    .send(NetEvent::OlmTrustResult {
                        session_id: session_id.into(),
                        device: replacement,
                        accepted: false,
                    })
                    .await;
            }
        }
        _ => {}
    }
    Ok(false)
}
