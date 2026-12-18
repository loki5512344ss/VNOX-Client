mod commands;
mod olm;
mod packets;
mod setup;

use super::{VoiceState, profile};
use crate::crypto::identity::Identity;
use crate::net::{SessionOptions, handshake};
use crate::proto::payloads::{PID_PING, PingPayload};
use crate::proto::{
    framing,
    types::{NetCommand, NetEvent},
    wire,
};
use anyhow::Result;
use commands::command_for_session;
use olm::drive_olm;
use std::time::Duration;
use tokio::sync::mpsc;
use tokio::time::{MissedTickBehavior, interval};

pub async fn session_loop(
    identity: &Identity,
    target: &mut crate::net::session::SessionTarget,
    options: &SessionOptions,
    restored: bool,
    cmd_rx: &mut mpsc::Receiver<NetCommand>,
    event_tx: &mpsc::Sender<NetEvent>,
) -> Result<()> {
    let address = target.address.clone();
    let channels = &mut target.channels;
    let setup::Established {
        peer,
        mut stream,
        mut seq,
        session_id,
        live_profiles,
        refresh_profiles,
        channel_structure,
        forums,
        device_delivery,
        livekit_voice,
        node_settings,
        trust_key,
    } = setup::establish(
        identity,
        &address,
        options,
        target.admission_proof.clone(),
        restored,
        event_tx,
    )
    .await?;
    let negotiated = crate::net::dm::devices::Negotiated {
        device_delivery,
        livekit_voice,
        channel_structure,
        forums,
    };
    let mut device_state = crate::net::dm::devices::State::new();
    let mut typed_state = crate::net::typed::State::new();
    let setup::InitialProfile {
        updates: mut profile_updates,
        proof: mut last_profile_proof,
        pending: mut pending_profile_actions,
    } = setup::initial_profile(
        identity,
        options,
        channels,
        live_profiles,
        &mut typed_state,
        negotiated,
        &mut stream,
        &mut seq,
        event_tx,
    )
    .await?;
    let profile_ready = !live_profiles || last_profile_proof.is_some();
    let (reader, mut stream) = tokio::io::split(stream);
    let mut incoming = framing::io::Reader::new(reader);
    let mut olm = olm::open(
        identity,
        options,
        &trust_key,
        &session_id,
        &mut crate::net::dm::devices::Writer {
            state: &mut device_state,
            negotiated,
            stream: &mut stream,
            seq: &mut seq,
            events: event_tx,
        },
    )
    .await?;
    let mut olm_tick = interval(Duration::from_millis(100));
    olm_tick.set_missed_tick_behavior(MissedTickBehavior::Delay);
    let mut voice_state: Option<VoiceState> = None;
    let mut used_voice_routes = std::collections::HashSet::new();
    let mut voice_endpoint: Option<std::net::SocketAddr> = None;
    let mut voice_tick = interval(Duration::from_secs(5));
    voice_tick.set_missed_tick_behavior(MissedTickBehavior::Delay);
    let mut ping_tick = interval(Duration::from_secs(2));
    ping_tick.set_missed_tick_behavior(MissedTickBehavior::Delay);

    let mut last_profile_refresh = profile_ready.then(std::time::Instant::now);
    let mut profile_job = profile::RefreshTask::default();
    if refresh_profiles && !profile_ready {
        profile_job.task = Some(profile::refresh(identity));
    }
    loop {
        if let Some(proof) = &options.admission_proof {
            handshake::validate_supplied_proof(identity, proof)?;
        }
        tokio::select! {
            _ = olm_tick.tick(), if olm.is_some() => {
                if let Some(machine) = olm.as_mut() {
                    let actions = machine.tick(std::time::Instant::now());
                    let mut writer = crate::net::dm::devices::Writer {
                        state: &mut device_state,
                        negotiated,
                        stream: &mut stream,
                        seq: &mut seq,
                        events: event_tx,
                    };
                    drive_olm(machine, actions, &session_id, &mut writer, options).await?;
                }
            }
            changed = profile_updates.changed(), if refresh_profiles => {
                if changed.is_ok() {
                    let update = profile_updates.borrow_and_update().clone();
                    if let Some(update) = update
                        && update.public_key == identity.pubkey_hex && update.epoch == crate::net::account::enrollment_epoch() {
                        if let Some(proof) = update.proof {
                            profile::send(live_profiles, &mut stream,&mut seq,proof,&mut last_profile_proof).await?;
                            last_profile_refresh = Some(std::time::Instant::now());
                            profile::actions(&mut stream,&mut seq,channels,&mut pending_profile_actions,&mut typed_state,negotiated,event_tx).await?;
                        } else {
                            last_profile_refresh = None;
                            if profile_job.task.is_none() {profile_job.task=Some(profile::refresh(identity));}
                        }
                    }
                }
            }
            result = async {
                match profile_job.task.as_mut() {
                    Some(task) => task.await,
                    None => std::future::pending().await,
                }
            }, if refresh_profiles && profile_job.task.is_some() => {
                profile_job.task = None;
                let latest = crate::net::account::latest_profile().filter(|update|update.public_key == identity.pubkey_hex && update.epoch == crate::net::account::enrollment_epoch());
                match result {
                    Ok(Ok(proof)) => {
                        if latest.as_ref().is_some_and(|update|update.proof.is_none()) {
                            // A mutation committed after this HTTP refresh: obtain its newer proof.
                            last_profile_refresh=None;profile_job.task=Some(profile::refresh(identity));continue;
                        }
                        let proof = latest.and_then(|update|update.proof).unwrap_or(proof);
                        profile::send(live_profiles, &mut stream,&mut seq,proof,&mut last_profile_proof).await?;
                    }
                    _ => {
                        let _=event_tx.send(NetEvent::ProfileWarning {message:"Central profile refresh failed; using last verified profile".into(),rejected_join:None}).await;
                    }
                }
                last_profile_refresh=Some(std::time::Instant::now());
                profile::actions(&mut stream,&mut seq,channels,&mut pending_profile_actions,&mut typed_state,negotiated,event_tx).await?;
            }
            _ = voice_tick.tick() => { if let Some(voice)=voice_state.as_mut() {voice.keep_alive().await?;} }
            _ = ping_tick.tick() => {
                let ts = now_ms();
                let payload = wire::encode(&PingPayload { timestamp: ts })?;
                framing::write(&mut stream, PID_PING, &mut seq, &payload).await?;
            }
            result = incoming.next() => {
                packets::handle(result?, packets::Context {identity, options, peer, session_id: &session_id, stream: &mut stream, seq: &mut seq, event_tx, channels, olm: &mut olm, devices: &mut device_state, typed: &mut typed_state, negotiated, node_settings, voice_state: &mut voice_state, voice_endpoint: &mut voice_endpoint, used_voice_routes: &mut used_voice_routes}).await?;
            }
            cmd = cmd_rx.recv() => {
                let cmd = match cmd {
                    Some(command) => match command_for_session(command, &session_id) {
                        Some(command) => Some(command),
                        None => continue,
                    },
                    None => None,
                };
                if commands::handle(cmd, commands::Context {identity, options, session_id: &session_id, stream: &mut stream, seq: &mut seq, event_tx, channels, olm: &mut olm, devices: &mut device_state, typed: &mut typed_state, negotiated, node_settings, voice_state: &mut voice_state, voice_endpoint: &mut voice_endpoint, forums, refresh_profiles, profile_job: &mut profile_job, pending_profile_actions: &mut pending_profile_actions, last_profile_refresh: &mut last_profile_refresh}).await? { return Ok(()); }
            }
        }
    }
}

pub(super) fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as i64
}

pub(super) fn track_channel(channels: &mut Vec<String>, channel_id: &str) {
    if !channels.iter().any(|c| c == channel_id) {
        channels.push(channel_id.to_string());
    }
}

#[cfg(test)]
#[path = "../../../../../tests/unit/net/session/handlers/core/session_fence_tests.rs"]
mod session_fence_tests;

#[cfg(test)]
#[path = "../../../../../tests/unit/olm/session/tests.rs"]
mod olm_session_tests;
