use super::super::VoiceState;
use super::olm::handle_olm_reply;
use crate::crypto::identity::Identity;
use crate::net::SessionOptions;
use crate::net::dm::devices::{Negotiated, State, Writer};
use crate::proto::{
    framing::RawPacket,
    types::NetEvent,
    v5::{VoiceConnectionState, server_frame},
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
    pub devices: &'a mut State,
    pub typed: &'a mut crate::net::typed::State,
    pub negotiated: Negotiated,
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
        devices,
        typed,
        negotiated,
        node_settings,
        voice_state,
        voice_endpoint,
        used_voice_routes,
    } = context;
    if let Some(event) = devices.incoming(&pkt) {
        let mut routing = DeviceRouting {
            olm,
            session_id,
            stream,
            seq,
            event_tx,
            devices,
            negotiated,
            options,
        };
        routing.deliver(event).await?;
        return Ok(());
    }
    if pkt.error.is_none()
        && let Some(server_frame::Body::Disconnect(_)) = &pkt.typed
    {
        return Err(anyhow::anyhow!("server disconnected"));
    }
    if pkt.request_id == 0
        && pkt.error.is_none()
        && matches!(
            &pkt.typed,
            Some(server_frame::Body::NodeSettingsUpdatedEvent(_))
        )
        && !node_settings
    {
        return Ok(());
    }
    if pkt.request_id == 0
        && pkt.error.is_none()
        && let Some(server_frame::Body::VoiceStateEvent(event)) = &pkt.typed
    {
        if event.state == VoiceConnectionState::Disconnected as i32
            && event.user_id == identity.pubkey_hex
        {
            if voice_state.as_ref().and_then(|value| value.channel_id())
                == Some(event.channel_id.as_str())
            {
                *voice_state = None;
                *voice_endpoint = None;
            }
            channels.retain(|id| id != &event.channel_id);
            let _ = event_tx
                .send(NetEvent::VoiceRevoked {
                    channel_id: event.channel_id.clone(),
                })
                .await;
        }
        return Ok(());
    }
    if pkt.request_id == 0
        && pkt.error.is_none()
        && let Some(server_frame::Body::VoiceSessionEvent(session)) = &pkt.typed
    {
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
        voice.configure(session.clone()).await?;
        *voice_state = Some(voice);
        return Ok(());
    }
    if pkt.typed.is_some() || pkt.error.is_some() {
        if let Some(mut event) = typed.incoming(&pkt) {
            if let NetEvent::NodeSettingsResult {
                session_id: event_session,
                ..
            } = &mut event
                && event_session.is_empty()
            {
                *event_session = session_id.to_owned();
            }
            if let NetEvent::ChannelState {
                kind,
                voice_endpoint: endpoint_text,
                ..
            } = &event
                && kind == "voice"
                && !endpoint_text.is_empty()
            {
                let mut endpoint: std::net::SocketAddr = endpoint_text.parse()?;
                if endpoint.ip().is_unspecified() {
                    endpoint.set_ip(peer.ip());
                }
                *voice_endpoint = Some(endpoint);
                if let Some(voice) = voice_state.as_mut() {
                    voice.set_endpoint(endpoint).await?;
                }
            }
            let _ = event_tx.send(event).await;
        }
        return Ok(());
    }
    Ok(())
}

struct DeviceRouting<'a, W> {
    olm: &'a mut Option<crate::net::dm::olm::Machine>,
    session_id: &'a str,
    stream: &'a mut W,
    seq: &'a mut u32,
    event_tx: &'a mpsc::Sender<NetEvent>,
    devices: &'a mut State,
    negotiated: Negotiated,
    options: &'a SessionOptions,
}

impl<W: tokio::io::AsyncWrite + Unpin> DeviceRouting<'_, W> {
    async fn deliver(&mut self, event: NetEvent) -> Result<()> {
        let now = std::time::Instant::now();
        match event {
            NetEvent::DeviceResult(result) => {
                let owned = self
                    .olm
                    .as_ref()
                    .is_some_and(|machine| machine.owns(&result.request_id));
                if !owned {
                    let _ = self.event_tx.send(NetEvent::DeviceResult(result)).await;
                    return Ok(());
                }
                let Some(machine) = self.olm.as_mut() else {
                    return Ok(());
                };
                let id = result.request_id.clone();
                let actions = machine.device_result(result, now);
                let mut writer = Writer {
                    state: &mut *self.devices,
                    negotiated: self.negotiated,
                    stream: &mut *self.stream,
                    seq: &mut *self.seq,
                    events: self.event_tx,
                };
                handle_olm_reply(
                    machine,
                    (&id, actions),
                    self.session_id,
                    &mut writer,
                    self.options,
                )
                .await
            }
            NetEvent::ToDeviceResult(result) => {
                let owned = self
                    .olm
                    .as_ref()
                    .is_some_and(|machine| machine.owns_delivery(&result.request_id));
                if !owned {
                    let _ = self.event_tx.send(NetEvent::ToDeviceResult(result)).await;
                    return Ok(());
                }
                #[cfg(debug_assertions)]
                if self
                    .options
                    .olm_test_observer
                    .as_ref()
                    .is_some_and(|observer| {
                        !observer(crate::net::OlmTestEvent::Incoming(result.clone()))
                    })
                {
                    return Ok(());
                }
                let Some(machine) = self.olm.as_mut() else {
                    return Ok(());
                };
                let id = result.request_id.clone();
                let actions = machine.delivery_result(result, now);
                let mut writer = Writer {
                    state: &mut *self.devices,
                    negotiated: self.negotiated,
                    stream: &mut *self.stream,
                    seq: &mut *self.seq,
                    events: self.event_tx,
                };
                handle_olm_reply(
                    machine,
                    (&id, actions),
                    self.session_id,
                    &mut writer,
                    self.options,
                )
                .await
            }
            NetEvent::OpaqueBlobResult(result) => {
                let _ = self.event_tx.send(NetEvent::OpaqueBlobResult(result)).await;
                Ok(())
            }
            NetEvent::MediaSessionResult(result) => {
                let _ = self
                    .event_tx
                    .send(NetEvent::MediaSessionResult(result))
                    .await;
                Ok(())
            }
            other => {
                let _ = self.event_tx.send(other).await;
                Ok(())
            }
        }
    }
}
