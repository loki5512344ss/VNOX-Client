use crate::crypto::identity::Identity;
use crate::net::SessionOptions;
use crate::proto::types::{NetCommand, NetEvent};
use crate::util::{encoding::hex, platform::paths};
use anyhow::Result;
use tokio::sync::mpsc;

pub(super) async fn open(
    identity: &Identity,
    options: &SessionOptions,
    trust_key: &str,
    lnex_phase1: bool,
    session_id: &str,
    writer: (&mut (impl tokio::io::AsyncWrite + Unpin), &mut u32),
    event_tx: &mpsc::Sender<NetEvent>,
) -> Result<Option<crate::net::dm::olm::Machine>> {
    let (stream, seq) = writer;
    let olm = if lnex_phase1 {
        let root = options
            .olm_state_dir
            .clone()
            .or_else(|| paths::data_local_dir().map(|path| path.join("vnox/olm")));
        let opened = root
            .ok_or_else(|| anyhow::anyhow!("local encrypted state directory unavailable"))
            .and_then(|root| {
                use sha2::{Digest, Sha256};
                let scope = trust_key;
                let gateway = hex::encode(&Sha256::digest(scope.as_bytes()));
                crate::net::dm::olm::Machine::open(
                    &root
                        .join(gateway)
                        .join(&identity.pubkey_hex)
                        .join("state.olm"),
                    identity,
                    scope,
                )
            });
        match opened {
            Ok(mut machine) => {
                let actions = machine.start(std::time::Instant::now());
                drive_olm(
                    &mut machine,
                    actions,
                    session_id,
                    stream,
                    seq,
                    event_tx,
                    options,
                )
                .await?;
                Some(machine)
            }
            Err(_) => {
                let _ = event_tx
                    .send(NetEvent::OlmUnavailable {
                        session_id: session_id.into(),
                    })
                    .await;
                let _ = event_tx
                    .send(NetEvent::OlmWarning {
                        session_id: session_id.to_owned(),
                        message:
                            "Encrypted local state could not be opened; messaging is unavailable"
                                .into(),
                    })
                    .await;
                None
            }
        }
    } else {
        let _ = event_tx
            .send(NetEvent::OlmUnavailable {
                session_id: session_id.into(),
            })
            .await;
        None
    };
    Ok(olm)
}

pub(super) async fn reject_olm_send(
    machine: &mut crate::net::dm::olm::Machine,
    message_id: &str,
    session: &str,
    events: &mpsc::Sender<NetEvent>,
) {
    let _ = events
        .send(NetEvent::OlmSendRejected {
            session_id: session.into(),
            message_id: message_id.into(),
        })
        .await;
    let message = if !machine.is_ready() {
        machine.stop();
        for action in machine.failed_jobs(crate::proto::types::OlmSendFailure::StorageUnavailable) {
            if let crate::net::dm::olm::Action::Failed {
                account,
                id,
                reason,
            } = action
            {
                let _ = events
                    .send(NetEvent::OlmSendFailed {
                        session_id: session.into(),
                        recipient_account_id: account,
                        message_id: id,
                        reason,
                    })
                    .await;
            }
        }
        let _ = events
            .send(NetEvent::OlmUnavailable {
                session_id: session.into(),
            })
            .await;
        "Encrypted messaging stopped. Reopen safely before retrying; uncertain records and your draft have been kept"
    } else {
        "Encrypted send could not be queued; your draft has been kept"
    };
    let _ = events
        .send(NetEvent::OlmWarning {
            session_id: session.into(),
            message: message.into(),
        })
        .await;
}

pub(super) async fn handle_olm_reply(
    machine: &mut crate::net::dm::olm::Machine,
    reply: (&str, Result<Vec<crate::net::dm::olm::Action>>),
    session: &str,
    stream: &mut (impl tokio::io::AsyncWrite + Unpin),
    seq: &mut u32,
    events: &mpsc::Sender<NetEvent>,
    options: &SessionOptions,
) -> Result<()> {
    let (id, actions) = reply;
    if actions.is_err() && machine.owns(id) {
        // Wrong typed operation leaves the valid outstanding request untouched.
        let _ = events
            .send(NetEvent::OlmWarning {
                session_id: session.into(),
                message: "Unrelated encrypted response ignored".into(),
            })
            .await;
        return Ok(());
    }
    drive_olm(machine, actions, session, stream, seq, events, options).await
}

pub(super) async fn drive_olm(
    machine: &mut crate::net::dm::olm::Machine,
    actions: Result<Vec<crate::net::dm::olm::Action>>,
    session: &str,
    stream: &mut (impl tokio::io::AsyncWrite + Unpin),
    seq: &mut u32,
    events: &mpsc::Sender<NetEvent>,
    _options: &SessionOptions,
) -> Result<()> {
    use crate::net::dm::olm::{Action, Request};
    let actions = match actions {
        Ok(actions) => actions,
        Err(error) => {
            let mut failures =
                machine.failed_jobs(crate::proto::types::OlmSendFailure::StorageUnavailable);
            machine.stop();
            failures.extend([
                Action::Unavailable,
                Action::Warning(format!(
                    "Encrypted messaging stopped: {error:#}. Reopen safely before retrying; uncertain records were retained"
                )),
            ]);
            failures
        }
    };
    for action in actions {
        let event = match action {
            Action::Request(request) => {
                if let Err(error) = machine.check_transmission(&request) {
                    for failure in
                        machine.failed_jobs(crate::proto::types::OlmSendFailure::StorageUnavailable)
                    {
                        if let Action::Failed {
                            account,
                            id,
                            reason,
                        } = failure
                        {
                            let _ = events
                                .send(NetEvent::OlmSendFailed {
                                    session_id: session.into(),
                                    recipient_account_id: account,
                                    message_id: id,
                                    reason,
                                })
                                .await;
                        }
                    }
                    let _ = events
                        .send(NetEvent::OlmUnavailable {
                            session_id: session.into(),
                        })
                        .await;
                    let _ = events
                        .send(NetEvent::OlmWarning {
                            session_id: session.into(),
                            message: format!("Encrypted retry stopped: {error:#}"),
                        })
                        .await;
                    break;
                }
                #[cfg(debug_assertions)]
                if let Request::Delivery(request) = &request
                    && let Some(observer) = &_options.olm_test_observer
                {
                    let _ = observer(crate::net::OlmTestEvent::Outgoing(request.clone()));
                }
                let command = match request {
                    Request::Device(request) => NetCommand::DeviceRequest(request),
                    Request::Delivery(request) => NetCommand::ToDeviceRequest(request),
                };
                crate::net::dm::phase1::write_command(true, stream, seq, &command, events).await?;
                continue;
            }
            Action::Ready(account_id) => NetEvent::OlmReady {
                session_id: session.into(),
                account_id,
            },
            Action::Unavailable => NetEvent::OlmUnavailable {
                session_id: session.into(),
            },
            Action::Message(message) => NetEvent::OlmMessage {
                session_id: session.into(),
                message,
            },
            Action::Warning(message) => NetEvent::OlmWarning {
                session_id: session.into(),
                message,
            },
            Action::Failed {
                account,
                id,
                reason,
            } => NetEvent::OlmSendFailed {
                session_id: session.into(),
                recipient_account_id: account,
                message_id: id,
                reason,
            },
            Action::State { account, id, state } => NetEvent::OlmSendState {
                session_id: session.into(),
                recipient_account_id: account,
                message_id: id,
                state,
            },
            Action::IdentityChanged {
                expected,
                replacement,
            } => NetEvent::OlmIdentityChanged {
                session_id: session.into(),
                expected,
                replacement,
            },
            Action::TrustResult { device, accepted } => NetEvent::OlmTrustResult {
                session_id: session.into(),
                device,
                accepted,
            },
        };
        let _ = events.send(event).await;
    }
    Ok(())
}
