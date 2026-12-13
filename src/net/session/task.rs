use tokio::sync::mpsc;
use tokio::time::sleep;
use tracing::{error, info};

use crate::crypto::identity::Identity;
use crate::net::SessionOptions;
use crate::net::trust::TransportError;
use crate::proto::types::{NetCommand, NetEvent};

use super::{
    handlers::session_loop,
    reconnect,
    switch::{ReconnectRequested, SessionTarget},
};

pub async fn net_task(
    identity: Identity,
    options: SessionOptions,
    mut cmd_rx: mpsc::Receiver<NetCommand>,
    event_tx: mpsc::Sender<NetEvent>,
) {
    let mut target: Option<SessionTarget> = None;
    let mut failures: u32 = 0;

    'session: loop {
        let Some(mut session) = target.take() else {
            match wait_for_connect(&identity, &options, &event_tx, &mut cmd_rx).await {
                Some(t) => {
                    failures = 0;
                    target = Some(t);
                }
                None => return,
            }
            continue;
        };

        if failures > 0 {
            let delay = reconnect::backoff_delay(failures - 1);
            let _ = event_tx
                .send(NetEvent::Reconnecting {
                    attempt: failures,
                    delay_secs: delay.as_secs(),
                })
                .await;
            let delay = sleep(delay);
            tokio::pin!(delay);
            loop {
                tokio::select! {
                    _ = &mut delay => break,
                    command = cmd_rx.recv() => match command {
                        Some(NetCommand::Connect {address,auto_reconnect}) => {
                            session.address=address;session.auto_reconnect=auto_reconnect;session.admission_proof=None;
                            failures=0;target=Some(session);continue 'session;
                        }
                        Some(NetCommand::ConnectWithProof {address,auto_reconnect,admission_proof}) => {
                            session.address=address;session.auto_reconnect=auto_reconnect;session.admission_proof=Some(admission_proof);
                            failures=0;target=Some(session);continue 'session;
                        }
                        Some(NetCommand::InviteBind {address,code}) => {
                            spawn_invite_bind(&identity,&options,&event_tx,address,code);
                        }
                        Some(NetCommand::LeaveChannel {channel_id}) => {
                            forget_rejoin_channel(&mut session, &channel_id);
                        }
                        Some(NetCommand::Disconnect) => {
                            failures=0;
                            let _=event_tx.send(NetEvent::Disconnected {reason:"disconnected".into(),will_retry:false}).await;
                            continue 'session;
                        }
                        None => return,
                        _ => {}
                    }
                }
            }
        }

        info!(
            "connecting to {} (attempt {})",
            session.address,
            failures + 1
        );

        let restored = failures > 0;
        match session_loop(
            &identity,
            &mut session,
            &options,
            restored,
            &mut cmd_rx,
            &event_tx,
        )
        .await
        {
            Ok(()) => {
                failures = 0;
                let _ = event_tx
                    .send(NetEvent::Disconnected {
                        reason: "disconnected".into(),
                        will_retry: false,
                    })
                    .await;
            }
            Err(e) => {
                if let Some(req) = e.downcast_ref::<ReconnectRequested>() {
                    info!("switching node to {}", req.address);
                    session.address = req.address.clone();
                    session.auto_reconnect = req.auto_reconnect;
                    failures = 0;
                    target = Some(session);
                    continue;
                }
                error!("session ended: {e}");
                // Trust failures and protocol mismatches never improve by retrying.
                let transport = e.downcast_ref::<TransportError>();
                if let Some(problem) = transport.and_then(TransportError::trust_problem) {
                    let _ = event_tx.send(NetEvent::TrustProblem(problem)).await;
                }
                let account_required = e
                    .downcast_ref::<crate::net::account::SignInRequired>()
                    .is_some();
                if account_required {
                    let _ = event_tx.send(NetEvent::AccountRequired).await;
                }
                let retry = should_retry(&e, session.auto_reconnect);
                let _ = event_tx
                    .send(NetEvent::Disconnected {
                        reason: e.to_string(),
                        will_retry: retry,
                    })
                    .await;
                if retry {
                    failures = failures.saturating_add(1);
                    target = Some(session);
                } else {
                    failures = 0;
                }
            }
        }
    }
}

/// An explicit leave during backoff must survive the next successful connection.
fn forget_rejoin_channel(target: &mut SessionTarget, channel_id: &str) {
    target.channels.retain(|channel| channel != channel_id);
}

fn should_retry(error: &anyhow::Error, enabled: bool) -> bool {
    enabled
        && error.downcast_ref::<TransportError>().is_none()
        && error
            .downcast_ref::<crate::net::account::SignInRequired>()
            .is_none()
}

async fn wait_for_connect(
    identity: &crate::crypto::identity::Identity,
    options: &crate::net::SessionOptions,
    event_tx: &mpsc::Sender<NetEvent>,
    cmd_rx: &mut mpsc::Receiver<NetCommand>,
) -> Option<SessionTarget> {
    loop {
        match cmd_rx.recv().await {
            Some(NetCommand::Connect {
                address,
                auto_reconnect,
            }) => {
                return Some(SessionTarget {
                    address,
                    auto_reconnect,
                    admission_proof: None,
                    channels: vec!["general".into()],
                });
            }
            Some(NetCommand::ConnectWithProof {
                address,
                auto_reconnect,
                admission_proof,
            }) => {
                return Some(SessionTarget {
                    address,
                    auto_reconnect,
                    admission_proof: Some(admission_proof),
                    channels: vec!["general".into()],
                });
            }
            Some(NetCommand::InviteBind { address, code }) => {
                spawn_invite_bind(identity, options, event_tx, address, code);
            }
            None => return None,
            Some(NetCommand::Disconnect) => continue,
            _ => {}
        }
    }
}

/// Run a pre-auth invite bind on its own connection; the result is reported as an event and
/// never triggers a session by itself.
fn spawn_invite_bind(
    identity: &crate::crypto::identity::Identity,
    options: &crate::net::SessionOptions,
    event_tx: &mpsc::Sender<NetEvent>,
    address: String,
    code: String,
) {
    let identity = identity.clone();
    let trust = options.trust.clone();
    let event_tx = event_tx.clone();
    tokio::spawn(async move {
        let outcome = crate::net::invite::request(&address, &trust, &identity, &code)
            .await
            .map_err(|e| {
                if let Some(rejected) = e.downcast_ref::<crate::net::invite::InviteRejected>() {
                    crate::net::invite::InviteError::Rejected(rejected.0.clone())
                } else {
                    crate::net::invite::InviteError::Transport(e.to_string())
                }
            });
        let _ = event_tx
            .send(NetEvent::InviteResult { address, outcome })
            .await;
    });
}

#[cfg(test)]
#[path = "../../../tests/unit/net/session/task/tests.rs"]
mod tests;
