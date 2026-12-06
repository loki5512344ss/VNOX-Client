use std::time::Duration;

use anyhow::{Context, Result};

use tokio::sync::mpsc;
use tokio::time::{MissedTickBehavior, interval};
use tracing::warn;

use crate::identity::Identity;
use crate::net::wire;
use crate::net::{
    SessionOptions, framing, handshake, internal,
    payloads::{
        ChannelCreatePayload, ChannelDeletePayload, ChannelEditPayload, ChannelStatePayload,
        Disconnect, JoinChannelPayload, LeaveChannelPayload, PID_ATTACHMENT_FETCH,
        PID_CHANNEL_CREATE, PID_CHANNEL_DELETE, PID_CHANNEL_EDIT, PID_CHANNEL_LIST,
        PID_CHANNEL_STATE, PID_CLIENT_FEATURES, PID_DISCONNECT, PID_JOIN_CHANNEL,
        PID_LEAVE_CHANNEL, PID_NODE_SETTINGS_REQUEST, PID_NODE_SETTINGS_RESULT, PID_PING,
        PID_READ_RECEIPT, PID_VOICE_SESSION, PID_VOICE_STATE, PingPayload, ReadReceipt,
    },
    types::{NetCommand, NetEvent},
};
use crate::util::{encoding::hex, platform::paths};

use super::super::switch::ReconnectRequested;
use super::{VoiceState, handle_cmd, profile};

pub async fn session_loop(
    identity: &Identity,
    address: &str,
    options: &SessionOptions,
    channels: &mut Vec<String>,
    restored: bool,
    cmd_rx: &mut mpsc::Receiver<NetCommand>,
    event_tx: &mpsc::Sender<NetEvent>,
) -> Result<()> {
    let trust = &options.trust;
    if let Some(proof) = &options.admission_proof {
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
        match &options.admission_proof {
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
    let lnex_phase1 = outcome.lnex_phase1;
    let session_id = outcome.session_id;
    let node_name = outcome.node_name;
    let private_mode = outcome.private_mode;
    let live_profiles = outcome.live_profiles;
    let refresh_profiles = live_profiles && options.admission_proof.is_none();
    let forums = outcome.forums;
    let _ = event_tx
        .send(NetEvent::Connected {
            gateway: connection.trust_key.clone(),
            session_id: session_id.clone(),
            node_name,
            restored,
            private_mode,
            node_admin: outcome.node_admin,
            node_settings: outcome.node_settings,
            channel_structure: outcome.channel_structure,
            forums: outcome.forums,
            lnex_phase1,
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
    let node_settings = outcome.node_settings;
    let mut profile_updates = crate::net::account::subscribe_profiles();
    let mut last_profile_proof = None;
    let mut pending_profile_actions = std::collections::VecDeque::new();
    if let Some(proof) = &options.admission_proof {
        profile::send(
            live_profiles,
            &mut stream,
            &mut seq,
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
        profile::send(
            live_profiles,
            &mut stream,
            &mut seq,
            proof,
            &mut last_profile_proof,
        )
        .await?;
    }
    let profile_ready = !live_profiles || last_profile_proof.is_some();
    for channel_id in channels.clone() {
        if profile_ready {
            framing::write(
                &mut stream,
                PID_JOIN_CHANNEL,
                &mut seq,
                &wire::encode(&JoinChannelPayload { channel_id })?,
            )
            .await?;
        } else {
            profile::enqueue(
                &mut pending_profile_actions,
                NetCommand::JoinChannel { channel_id },
            );
        }
    }

    let (reader, mut stream) = tokio::io::split(stream);
    let mut incoming = framing::io::Reader::new(reader);
    let mut olm = if lnex_phase1 {
        let root = options
            .olm_state_dir
            .clone()
            .or_else(|| paths::data_local_dir().map(|path| path.join("vnox/olm")));
        let opened = root
            .ok_or_else(|| anyhow::anyhow!("local encrypted state directory unavailable"))
            .and_then(|root| {
                use sha2::{Digest, Sha256};
                let scope = &connection.trust_key;
                let gateway = hex::encode(&Sha256::digest(scope.as_bytes()));
                crate::net::olm::Machine::open(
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
                    &session_id,
                    &mut stream,
                    &mut seq,
                    event_tx,
                    options,
                )
                .await?;
                Some(machine)
            }
            Err(_) => {
                let _ = event_tx
                    .send(NetEvent::OlmWarning {
                        session_id: session_id.clone(),
                        message:
                            "Encrypted local state could not be opened; messaging is unavailable"
                                .into(),
                    })
                    .await;
                None
            }
        }
    } else {
        None
    };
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
                    drive_olm(machine, actions, &session_id, &mut stream, &mut seq, event_tx, options).await?;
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
                            profile::actions(&mut stream,&mut seq,identity,channels,&mut pending_profile_actions).await?;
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
                profile::actions(&mut stream,&mut seq,identity,channels,&mut pending_profile_actions).await?;
            }
            _ = voice_tick.tick() => { if let Some(voice)=voice_state.as_mut() {voice.keep_alive().await?;} }
            _ = ping_tick.tick() => {
                let ts = now_ms();
                let payload = wire::encode(&PingPayload { timestamp: ts })?;
                framing::write(&mut stream, PID_PING, &mut seq, &payload).await?;
            }
            result = incoming.next() => {
                let pkt = result?;
                if lnex_phase1 && pkt.payload.len() <= 1_048_576 {
                    let now = std::time::Instant::now();
                    let handled = match pkt.packet_id {
                        crate::net::payloads::PID_DEVICE_RESULT => {
                            let reply: wire::DeviceResult = wire::decode(&pkt.payload)?;
                            if let Some(machine) = olm.as_mut().filter(|machine| machine.owns(&reply.request_id)) {
                                let id = reply.request_id.clone();
                                let actions = machine.device_result(reply, now);
                                handle_olm_reply(machine, (&id, actions), &session_id, &mut stream, &mut seq, event_tx, options).await?;
                                true
                            } else { false }
                        }
                        crate::net::payloads::PID_TO_DEVICE_RESULT => {
                            let reply: wire::ToDeviceResult = wire::decode(&pkt.payload)?;
                            if let Some(machine) = olm.as_mut().filter(|machine| machine.owns_delivery(&reply.request_id)) {
                                #[cfg(debug_assertions)]
                                if options.olm_test_observer.as_ref().is_some_and(|observer| !observer(crate::net::OlmTestEvent::Incoming(reply.clone()))) { continue; }
                                let id = reply.request_id.clone();
                                let actions = machine.delivery_result(reply, now);
                                handle_olm_reply(machine, (&id, actions), &session_id, &mut stream, &mut seq, event_tx, options).await?;
                                true
                            } else { false }
                        }
                        _ => false,
                    };
                    if handled { continue; }
                }
                if pkt.packet_id == PID_VOICE_SESSION {
                    let session:wire::VoiceSession=wire::decode(&pkt.payload)?;
                    anyhow::ensure!(session.route_id.len()==16 && session.c2s_key.len()==32 && session.s2c_key.len()==32,"invalid voice credentials");
                    anyhow::ensure!(used_voice_routes.len()<1024 && used_voice_routes.insert(session.route_id.clone()),"voice credentials must be fresh; reconnect required");
                    let mut voice=VoiceState::new(event_tx,peer.is_ipv6()).await?;
                    if let Some(endpoint)=voice_endpoint {voice.set_endpoint(endpoint).await?;}
                    voice.configure(session).await?;
                    voice_state=Some(voice);continue;
                }
                if pkt.packet_id == PID_VOICE_STATE {
                    let state:wire::VoiceState=wire::decode(&pkt.payload)?;
                    if state.state=="disconnected" && state.user_id==identity.pubkey_hex {
                        if voice_state.as_ref().and_then(|value|value.channel_id())==Some(state.channel_id.as_str()) {voice_state=None;voice_endpoint=None;}
                        channels.retain(|id|id!=&state.channel_id);
                        let _=event_tx.send(NetEvent::VoiceRevoked {channel_id:state.channel_id}).await;
                    }
                    continue;
                }
                if pkt.packet_id == PID_NODE_SETTINGS_RESULT && node_settings {
                    let result = wire::decode(&pkt.payload)?;
                    let _ = event_tx.send(NetEvent::NodeSettingsResult { session_id: session_id.clone(), result }).await;
                    continue;
                }
                if pkt.packet_id == PID_CHANNEL_STATE
                    && let Ok(p) = wire::decode::<ChannelStatePayload>(&pkt.payload)
                    && p.kind == "voice" && !p.voice_endpoint.is_empty()
                {
                    let mut endpoint:std::net::SocketAddr=p.voice_endpoint.parse()?;
                    if endpoint.ip().is_unspecified() {endpoint.set_ip(peer.ip());}
                    voice_endpoint=Some(endpoint);
                    if let Some(voice)=voice_state.as_mut(){voice.set_endpoint(endpoint).await?;}
                }
                internal::dispatch::incoming_negotiated(pkt.packet_id, &pkt.payload, event_tx, lnex_phase1).await?;
            }
            cmd = cmd_rx.recv() => {
                let cmd = match cmd {
                    Some(command) => match command_for_session(command, &session_id) {
                        Some(command) => Some(command),
                        None => continue,
                    },
                    None => None,
                };
                match cmd {
                    Some(NetCommand::OlmSend { recipient_account_id, message_id, content, timestamp }) => {
                        if let Some(machine) = olm.as_mut() {
                            let actions = machine.send(&recipient_account_id, &message_id, &content, timestamp, std::time::Instant::now());
                            match actions {
                                Ok(actions) => drive_olm(machine, Ok(actions), &session_id, &mut stream, &mut seq, event_tx, options).await?,
                                Err(_) => {
                                    reject_olm_send(machine, &message_id, &session_id, event_tx).await;
                                }
                            }
                        } else {
                            let _ = event_tx.send(NetEvent::OlmSendRejected { session_id:session_id.clone(), message_id }).await;
                            let _ = event_tx.send(NetEvent::OlmWarning { session_id:session_id.clone(), message:"This gateway does not support encrypted messaging; your draft has been kept".into() }).await;
                        }
                    }
                    Some(command @ (NetCommand::DeviceRequest(_) | NetCommand::ToDeviceRequest(_) | NetCommand::OpaqueBlobRequest(_))) => {
                        crate::net::phase1::write_command(lnex_phase1, &mut stream, &mut seq, &command, event_tx).await?;
                    }
                    Some(NetCommand::AttachmentFetch { request_id, channel_id, attachment_id }) => {
                        framing::write(&mut stream, PID_ATTACHMENT_FETCH, &mut seq,
                            &wire::encode(&wire::AttachmentFetch { request_id, channel_id, attachment_id })?).await?;
                    }
                    None | Some(NetCommand::Disconnect) => {
                        profile::cancel(&mut profile_job, &mut pending_profile_actions);
                        let _ = framing::write(&mut stream, PID_DISCONNECT, &mut seq,
                            &wire::encode(&Disconnect {reason: "bye".into()})?).await;
                        return Ok(());
                    }
                    Some(NetCommand::Connect { address, auto_reconnect }) => {
                        profile::cancel(&mut profile_job, &mut pending_profile_actions);
                        warn!("connect while connected to {address}, reconnecting");
                        if channels.is_empty() {
                            *channels = vec!["general".into()];
                        }
                        return Err(anyhow::Error::new(ReconnectRequested {
                            address,
                            auto_reconnect,
                        }));
                    }
                    Some(command @ (NetCommand::JoinChannel { .. } | NetCommand::SendChat { .. } | NetCommand::AttachmentUpload { .. } | NetCommand::ForumRequest(_))) => {
                        if let NetCommand::ForumRequest(request) = &command {
                            if !forums { crate::net::forum::unsupported(request, event_tx).await; continue; }
                            if !crate::net::forum::is_mutation(request) { crate::net::forum::write(&mut stream, &mut seq, request).await?; continue; }
                        }
                        let rejected_join = if let NetCommand::JoinChannel {channel_id}=&command {Some(channel_id.clone())} else {None};
                        let upload = if let NetCommand::AttachmentUpload {request_id,channel_id,data}=&command {
                            if data.is_empty() || data.len()>3*1024*1024 || request_id.len()>128 || channel_id.len()>128 {
                                let _=event_tx.send(NetEvent::AttachmentResult(wire::AttachmentResult {request_id:request_id.clone(),channel_id:channel_id.clone(),error:"invalid image upload (maximum 3 MiB)".into(),..Default::default()})).await;continue;
                            }
                            Some((request_id.clone(),channel_id.clone()))
                        } else {None};
                        let forum_request = if let NetCommand::ForumRequest(request) = &command { Some(wire::ForumRequest { request_id:request.request_id.clone(),operation:request.operation,channel_id:request.channel_id.clone(),topic_id:request.topic_id.clone(),..Default::default() }) } else { None };
                        if !profile::enqueue(&mut pending_profile_actions, command) {
                            if let Some(request) = forum_request { crate::net::forum::error(&request, "Too many pending profile actions; retry shortly", event_tx).await; continue; }
                            if let Some((request_id,channel_id))=upload {
                                let _=event_tx.send(NetEvent::AttachmentResult(wire::AttachmentResult {request_id,channel_id,error:"Too many pending profile actions; retry shortly".into(),..Default::default()})).await;
                            } else {let _=event_tx.send(NetEvent::ProfileWarning {message:"Too many pending profile actions; retry shortly".into(),rejected_join}).await;}
                            continue;
                        }
                        if profile::due(refresh_profiles, last_profile_refresh) {
                            if profile_job.task.is_none() {profile_job.task=Some(profile::refresh(identity));}
                        } else {
                            profile::actions(&mut stream,&mut seq,identity,channels,&mut pending_profile_actions).await?;
                        }
                    }
                    Some(NetCommand::LeaveChannel { channel_id }) => {
                        profile::cancel_channel(&mut pending_profile_actions, &channel_id);
                        channels.retain(|c| c != &channel_id);
                        if voice_state.as_ref().and_then(|value|value.channel_id())==Some(channel_id.as_str()) {voice_state=None;voice_endpoint=None;}
                        framing::write(&mut stream, PID_LEAVE_CHANNEL, &mut seq,
                            &wire::encode(&LeaveChannelPayload { channel_id })?).await?;
                    }
                    Some(NetCommand::ChannelCreate { channel_id, channel_name, kind, guild_id, parent_id, position }) => {
                        let payload = wire::encode(&ChannelCreatePayload {
                            channel_id,
                            channel_name,
                            kind,
                            guild_id, parent_id, position,
                        })?;
                        framing::write(&mut stream, PID_CHANNEL_CREATE, &mut seq, &payload).await?;
                    }
                    Some(NetCommand::ChannelEdit { channel_id, channel_name, parent_id, position }) => {
                        let payload = wire::encode(&ChannelEditPayload { channel_id, channel_name, parent_id, position })?;
                        framing::write(&mut stream, PID_CHANNEL_EDIT, &mut seq, &payload).await?;
                    }
                    Some(NetCommand::ChannelDelete { channel_id }) => {
                        let payload = wire::encode(&ChannelDeletePayload { channel_id })?;
                        framing::write(&mut stream, PID_CHANNEL_DELETE, &mut seq, &payload).await?;
                    }
                    Some(NetCommand::NodeSettingsRequest(request)) => {
                        if node_settings { framing::write(&mut stream, PID_NODE_SETTINGS_REQUEST, &mut seq, &wire::encode(&request)?).await?; }
                    }
                    Some(NetCommand::ChannelList) => {
                        framing::write(&mut stream, PID_CHANNEL_LIST, &mut seq, b"").await?;
                    }
                    Some(NetCommand::SendVoice { channel_id, voice_seq: voice_pkt_seq, timestamp, opus_data }) => {
                        if let Some(voice)=voice_state.as_mut(){voice.send(Some(channel_id), voice_pkt_seq, timestamp, &opus_data).await?;}
                    }
                    Some(NetCommand::ReadReceipt { channel_id, last_read_message_id }) => {
                        let payload = wire::encode(&ReadReceipt {channel_id,last_read_message_id,user_id: identity.pubkey_hex.clone()})?;
                        framing::write(&mut stream, PID_READ_RECEIPT, &mut seq, &payload).await?;
                    }
                    Some(other) => handle_cmd(other, &mut stream, &mut seq, identity).await?,
                }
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

pub(super) fn uuid_v4() -> String {
    uuid::Uuid::new_v4().to_string()
}

pub(super) fn track_channel(channels: &mut Vec<String>, channel_id: &str) {
    if !channels.iter().any(|c| c == channel_id) {
        channels.push(channel_id.to_string());
    }
}

/// UI tasks can outlive a node switch. Only the original authenticated session may
/// consume their channel mutation; wrappers cannot smuggle a connect or arbitrary command.
fn command_for_session(command: NetCommand, current: &str) -> Option<NetCommand> {
    match command {
        NetCommand::ForSession {
            session_id,
            command,
        } => (session_id == current
            && matches!(
                &*command,
                NetCommand::ForumRequest(_)
                    | NetCommand::OlmSend { .. }
                    | NetCommand::DmStart { .. }
                    | NetCommand::JoinChannel { .. }
                    | NetCommand::ChannelCreate { .. }
                    | NetCommand::ChannelEdit { .. }
                    | NetCommand::ChannelDelete { .. }
                    | NetCommand::NodeSettingsRequest(_)
            ))
        .then_some(*command),
        NetCommand::OlmSend { .. } => None,
        command => Some(command),
    }
}

async fn reject_olm_send(
    machine: &mut crate::net::olm::Machine,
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

async fn handle_olm_reply(
    machine: &mut crate::net::olm::Machine,
    reply: (&str, Result<Vec<crate::net::olm::Action>>),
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

async fn drive_olm(
    machine: &mut crate::net::olm::Machine,
    actions: Result<Vec<crate::net::olm::Action>>,
    session: &str,
    stream: &mut (impl tokio::io::AsyncWrite + Unpin),
    seq: &mut u32,
    events: &mpsc::Sender<NetEvent>,
    _options: &SessionOptions,
) -> Result<()> {
    use crate::net::olm::{Action, Request};
    let actions = match actions {
        Ok(actions) => actions,
        Err(error) => {
            machine.stop();
            vec![
                Action::Unavailable,
                Action::Warning(format!(
                    "Encrypted messaging stopped: {error:#}. Reopen safely before retrying; uncertain records were retained"
                )),
            ]
        }
    };
    for action in actions {
        let event = match action {
            Action::Request(request) => {
                if let Err(error) = machine.check_transmission(&request) {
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
                crate::net::phase1::write_command(true, stream, seq, &command, events).await?;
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
        };
        let _ = events.send(event).await;
    }
    Ok(())
}

#[cfg(test)]
mod session_fence_tests {
    include!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/unit/net__session__handlers__core__session_fence_tests.rs"
    ));
}

#[cfg(test)]
mod olm_session_tests {
    include!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/unit/olm_session.rs"
    ));
}
