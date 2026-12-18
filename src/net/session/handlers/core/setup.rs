use super::super::profile;
use crate::crypto::identity::Identity;
use crate::net::{SessionOptions, handshake};
use crate::proto::payloads::PID_CLIENT_FEATURES;
use crate::proto::{
    framing,
    types::{NetCommand, NetEvent},
    wire,
};
use anyhow::{Context, Result};
use std::time::Duration;
use tokio::sync::mpsc;

pub(super) async fn establish(
    identity: &Identity,
    address: &str,
    options: &SessionOptions,
    admission_proof: Option<Vec<u8>>,
    restored: bool,
    event_tx: &mpsc::Sender<NetEvent>,
) -> Result<Established> {
    let trust = &options.trust;
    // A per-connect proof (embedded invite bind) overrides the stored enrollment proof.
    let effective_proof = admission_proof.or_else(|| options.admission_proof.clone());
    if let Some(proof) = &effective_proof {
        handshake::validate_supplied_proof(identity, proof)?;
    }
    let connection = tokio::time::timeout(
        Duration::from_secs(10),
        crate::net::transport::connect_with_peer(address, trust),
    )
    .await
    .context("gateway connection timed out")??;
    let peer = connection.peer;
    let mut stream = connection.stream;
    let mut seq = 0u32;

    let outcome = tokio::time::timeout(Duration::from_secs(10), async {
        let expected = connection
            .record
            .as_ref()
            .and_then(|record| record.identity.as_deref());
        match &effective_proof {
            Some(proof) => {
                handshake::run_with_proof(
                    &mut stream,
                    identity,
                    &mut seq,
                    &connection.binding,
                    &connection.trust_key,
                    expected,
                    proof.clone(),
                )
                .await
            }
            None => {
                handshake::run(
                    &mut stream,
                    identity,
                    &mut seq,
                    &connection.binding,
                    &connection.trust_key,
                    expected,
                )
                .await
            }
        }
    })
    .await
    .context("gateway handshake timed out")??;
    // The identity is learned inside an already trusted channel and then pinned.
    if let Err(error) = trust.set_identity(&connection.trust_key, &outcome.server_identity) {
        tracing::warn!(%error, "could not store the server identity");
    }
    let client_features = outcome.client_features();
    let device_delivery = outcome.device_delivery();
    let livekit_voice = outcome.livekit_voice();
    let node_settings = outcome.node_settings();
    let channel_structure = outcome.channel_structure();
    let live_profiles = outcome.live_profiles();
    let refresh_profiles = live_profiles && effective_proof.is_none();
    let forums = outcome.forums();
    let embedded_central = outcome.embedded_central;
    let node_admin = outcome.node_admin;
    let session_id = outcome.session_id;
    let node_name = outcome.node_name;
    let private_mode = outcome.private_mode;
    let _ = event_tx
        .send(NetEvent::Connected {
            gateway: connection.trust_key.clone(),
            session_id: session_id.clone(),
            node_name,
            restored,
            private_mode,
            node_admin,
            node_settings,
            channel_structure,
            forums,
            device_delivery,
            embedded_central,
        })
        .await;

    if let Some(features) = client_features {
        framing::write(
            &mut stream,
            PID_CLIENT_FEATURES,
            &mut seq,
            &wire::encode(&features)?,
        )
        .await?;
    }
    Ok(Established {
        peer,
        stream,
        seq,
        session_id,
        live_profiles,
        refresh_profiles,
        channel_structure,
        forums,
        device_delivery,
        livekit_voice,
        node_settings,
        trust_key: connection.trust_key,
    })
}

pub(super) struct Established {
    pub trust_key: String,
    pub peer: std::net::SocketAddr,
    pub stream: crate::net::transport::Stream,
    pub seq: u32,
    pub session_id: String,
    pub live_profiles: bool,
    pub refresh_profiles: bool,
    pub channel_structure: bool,
    pub forums: bool,
    pub device_delivery: bool,
    pub livekit_voice: bool,
    pub node_settings: bool,
}

pub(super) struct InitialProfile {
    pub updates: tokio::sync::watch::Receiver<Option<crate::net::account::ProfileUpdate>>,
    pub proof: Option<Vec<u8>>,
    pub pending: std::collections::VecDeque<NetCommand>,
}

#[allow(
    clippy::too_many_arguments,
    reason = "Initial profile setup needs identity, negotiation and stream context."
)]
pub(super) async fn initial_profile(
    identity: &Identity,
    options: &SessionOptions,
    channels: &[String],
    live_profiles: bool,
    typed: &mut crate::net::typed::State,
    negotiated: crate::net::dm::devices::Negotiated,
    stream: &mut crate::net::transport::Stream,
    seq: &mut u32,
    event_tx: &mpsc::Sender<NetEvent>,
) -> Result<InitialProfile> {
    let profile_updates = crate::net::account::subscribe_profiles();
    let mut last_profile_proof = None;
    let mut pending_profile_actions = std::collections::VecDeque::new();
    if let Some(proof) = &options.admission_proof {
        profile::send(
            live_profiles,
            stream,
            seq,
            proof.clone(),
            &mut last_profile_proof,
        )
        .await?;
    } else if live_profiles
        && let Some(update) = crate::net::account::latest_profile()
        && update.public_key == identity.pubkey_hex
        && update.epoch == crate::net::account::enrollment_epoch()
        && let Some(proof) = update.proof
    {
        profile::send(live_profiles, stream, seq, proof, &mut last_profile_proof).await?;
    }
    let profile_ready = !live_profiles || last_profile_proof.is_some();
    for channel_id in channels.iter().cloned() {
        if profile_ready {
            let command = NetCommand::JoinChannel { channel_id };
            if !typed
                .write_command(negotiated, stream, seq, &command, event_tx)
                .await?
            {
                anyhow::bail!("join channel must use a typed v5 body");
            }
        } else {
            profile::enqueue(
                &mut pending_profile_actions,
                NetCommand::JoinChannel { channel_id },
            );
        }
    }

    Ok(InitialProfile {
        updates: profile_updates,
        proof: last_profile_proof,
        pending: pending_profile_actions,
    })
}
