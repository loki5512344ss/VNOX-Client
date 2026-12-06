use super::super::VoiceState;
use super::olm::handle_olm_reply;
use crate::crypto::identity::Identity;
use crate::net::{SessionOptions, features::internal};
use crate::proto::{
    framing::RawPacket,
    payloads::{
        ChannelStatePayload, PID_CHANNEL_STATE, PID_NODE_SETTINGS_RESULT, PID_VOICE_SESSION,
        PID_VOICE_STATE,
    },
    types::NetEvent,
    wire,
};
use anyhow::Result;
use tokio::sync::mpsc;

pub(super) struct Context<'a, W> {
    pub identity: &'a Identity,
    pub options: &'a SessionOptions,
    pub peer: std::net::SocketAddr,
    pub session_id: &'a str,
    pub stream: &'a mut W,
    pub seq: &'a mut u32,
    pub event_tx: &'a mpsc::Sender<NetEvent>,
    pub channels: &'a mut Vec<String>,
    pub olm: &'a mut Option<crate::net::dm::olm::Machine>,
    pub lnex_phase1: bool,
    pub node_settings: bool,
    pub voice_state: &'a mut Option<VoiceState>,
    pub voice_endpoint: &'a mut Option<std::net::SocketAddr>,
    pub used_voice_routes: &'a mut std::collections::HashSet<Vec<u8>>,
}

pub(super) async fn handle(
    pkt: RawPacket,
    context: Context<'_, impl tokio::io::AsyncWrite + Unpin>,
) -> Result<()> {
    let Context {
        identity,
        options,
        peer,
        session_id,
        stream,
        seq,
        event_tx,
        channels,
        olm,
        lnex_phase1,
        node_settings,
        voice_state,
        voice_endpoint,
        used_voice_routes,
    } = context;
    if lnex_phase1 && pkt.payload.len() <= 1_048_576 {
        let now = std::time::Instant::now();
        let handled = match pkt.packet_id {
            crate::proto::payloads::PID_DEVICE_RESULT => {
                let reply: wire::DeviceResult = wire::decode(&pkt.payload)?;
                if let Some(machine) = olm
                    .as_mut()
                    .filter(|machine| machine.owns(&reply.request_id))
                {
                    let id = reply.request_id.clone();
                    let actions = machine.device_result(reply, now);
                    handle_olm_reply(
                        machine,
                        (&id, actions),
                        session_id,
                        stream,
                        seq,
                        event_tx,
                        options,
                    )
                    .await?;
                    true
                } else {
                    false
                }
            }
            crate::proto::payloads::PID_TO_DEVICE_RESULT => {
                let reply: wire::ToDeviceResult = wire::decode(&pkt.payload)?;
                if let Some(machine) = olm
                    .as_mut()
                    .filter(|machine| machine.owns_delivery(&reply.request_id))
                {
                    #[cfg(debug_assertions)]
                    if options.olm_test_observer.as_ref().is_some_and(|observer| {
                        !observer(crate::net::OlmTestEvent::Incoming(reply.clone()))
                    }) {
                        return Ok(());
                    }
                    let id = reply.request_id.clone();
                    let actions = machine.delivery_result(reply, now);
                    handle_olm_reply(
                        machine,
                        (&id, actions),
                        session_id,
                        stream,
                        seq,
                        event_tx,
                        options,
                    )
                    .await?;
                    true
                } else {
                    false
                }
            }
            _ => false,
        };
        if handled {
            return Ok(());
        }
    }
    if pkt.packet_id == PID_VOICE_SESSION {
        let session: wire::VoiceSession = wire::decode(&pkt.payload)?;
        anyhow::ensure!(
            session.route_id.len() == 16
                && session.c2s_key.len() == 32
                && session.s2c_key.len() == 32,
            "invalid voice credentials"
        );
        anyhow::ensure!(
            used_voice_routes.len() < 1024 && used_voice_routes.insert(session.route_id.clone()),
            "voice credentials must be fresh; reconnect required"
        );
        let mut voice = VoiceState::new(event_tx, peer.is_ipv6()).await?;
        if let Some(endpoint) = *voice_endpoint {
            voice.set_endpoint(endpoint).await?;
        }
        voice.configure(session).await?;
        *voice_state = Some(voice);
        return Ok(());
    }
    if pkt.packet_id == PID_VOICE_STATE {
        let state: wire::VoiceState = wire::decode(&pkt.payload)?;
        if state.state == "disconnected" && state.user_id == identity.pubkey_hex {
            if voice_state.as_ref().and_then(|value| value.channel_id())
                == Some(state.channel_id.as_str())
            {
                *voice_state = None;
                *voice_endpoint = None;
            }
            channels.retain(|id| id != &state.channel_id);
            let _ = event_tx
                .send(NetEvent::VoiceRevoked {
                    channel_id: state.channel_id,
                })
                .await;
        }
        return Ok(());
    }
    if pkt.packet_id == PID_NODE_SETTINGS_RESULT && node_settings {
        let result = wire::decode(&pkt.payload)?;
        let _ = event_tx
            .send(NetEvent::NodeSettingsResult {
                session_id: session_id.to_owned(),
                result,
            })
            .await;
        return Ok(());
    }
    if pkt.packet_id == PID_CHANNEL_STATE
        && let Ok(p) = wire::decode::<ChannelStatePayload>(&pkt.payload)
        && p.kind == "voice"
        && !p.voice_endpoint.is_empty()
    {
        let mut endpoint: std::net::SocketAddr = p.voice_endpoint.parse()?;
        if endpoint.ip().is_unspecified() {
            endpoint.set_ip(peer.ip());
        }
        *voice_endpoint = Some(endpoint);
        if let Some(voice) = voice_state.as_mut() {
            voice.set_endpoint(endpoint).await?;
        }
    }
    internal::dispatch::incoming_negotiated(pkt.packet_id, &pkt.payload, event_tx, lnex_phase1)
        .await?;
    Ok(())
}
