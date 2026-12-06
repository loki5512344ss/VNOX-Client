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
            match wait_for_connect(&mut cmd_rx).await {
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
                            session.address=address;session.auto_reconnect=auto_reconnect;
                            failures=0;target=Some(session);continue 'session;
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
            &session.address,
            &options,
            &mut session.channels,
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

async fn wait_for_connect(cmd_rx: &mut mpsc::Receiver<NetCommand>) -> Option<SessionTarget> {
    loop {
        match cmd_rx.recv().await {
            Some(NetCommand::Connect {
                address,
                auto_reconnect,
            }) => {
                return Some(SessionTarget {
                    address,
                    auto_reconnect,
                    channels: vec!["general".into()],
                });
            }
            None => return None,
            Some(NetCommand::Disconnect) => continue,
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    include!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/unit/net__session__task__tests.rs"
    ));
}
