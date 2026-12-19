use crate::net::features::voice::{self, Credentials, ReplayWindow};
use crate::proto::types::NetEvent;
use anyhow::Result;
use std::{
    net::SocketAddr,
    sync::{Arc, Mutex},
};
use tokio::{net::UdpSocket, sync::mpsc};

struct ReceiveState {
    credentials: Credentials,
    endpoint: SocketAddr,
    replay: ReplayWindow,
}
pub struct State {
    udp: Arc<UdpSocket>,
    credentials: Option<Credentials>,
    endpoint: Option<SocketAddr>,
    receive: Arc<Mutex<Option<ReceiveState>>>,
    receiver: tokio::task::JoinHandle<()>,
    sequence: u64,
}
impl State {
    pub async fn new(event_tx: &mpsc::Sender<NetEvent>, ipv6: bool) -> Result<Self> {
        let udp = Arc::new(UdpSocket::bind(if ipv6 { "[::]:0" } else { "0.0.0.0:0" }).await?);
        let receive = Arc::new(Mutex::new(None::<ReceiveState>));
        let worker_udp = udp.clone();
        let worker_state = receive.clone();
        let events = event_tx.clone();
        let receiver = tokio::spawn(async move {
            let mut bytes = vec![0u8; voice::MAX_DATAGRAM + 1];
            let mut rejected: u64 = 0;
            while let Ok((length, source)) = worker_udp.recv_from(&mut bytes).await {
                let event = {
                    let Ok(mut state) = worker_state.lock() else {
                        break;
                    };
                    let Some(state) = state.as_mut() else {
                        continue;
                    };
                    if source != state.endpoint {
                        // A relay answering from another address looks exactly like silence.
                        rejected += 1;
                        if rejected == 1 || rejected.is_multiple_of(500) {
                            tracing::warn!(
                                %source,
                                expected = %state.endpoint,
                                rejected,
                                "voice datagram from an unexpected address ignored"
                            );
                        }
                        continue;
                    }
                    let (sequence, frame) =
                        match voice::decode(&state.credentials, &bytes[..length]) {
                            Ok(decoded) => decoded,
                            Err(error) => {
                                rejected += 1;
                                if rejected == 1 || rejected.is_multiple_of(500) {
                                    tracing::warn!(%error, rejected, "voice datagram rejected");
                                }
                                continue;
                            }
                        };
                    if !state.replay.accept(sequence) || frame.opus.is_empty() {
                        continue;
                    }
                    NetEvent::VoicePacket {
                        channel_id: voice::channel_key(&frame.channel_id),
                        voice_seq: frame.voice_seq,
                        timestamp: frame.timestamp,
                        sender: source,
                        sender_id: frame.sender_user_id,
                        opus_data: frame.opus,
                    }
                };
                if events.send(event).await.is_err() {
                    break;
                }
            }
        });
        Ok(Self {
            udp,
            credentials: None,
            endpoint: None,
            receive,
            receiver,
            sequence: 0,
        })
    }
    pub async fn configure(&mut self, session: crate::proto::v5::VoiceSessionEvent) -> Result<()> {
        let credentials = Credentials::try_from(session)?;
        if self
            .credentials
            .as_ref()
            .is_some_and(|old| old.route_id == credentials.route_id)
        {
            anyhow::bail!("voice credentials must be fresh on each join");
        }
        self.credentials = Some(credentials);
        self.sequence = 0;
        self.sync_receive();
        self.keep_alive().await
    }
    pub async fn set_endpoint(&mut self, endpoint: SocketAddr) -> Result<()> {
        if self.endpoint == Some(endpoint) {
            return Ok(());
        }
        self.endpoint = Some(endpoint);
        self.sync_receive();
        self.keep_alive().await
    }
    fn sync_receive(&self) {
        if let Ok(mut state) = self.receive.lock() {
            if let Some((credentials, endpoint)) = self.credentials.as_ref().zip(self.endpoint) {
                if let Some(existing) = state
                    .as_mut()
                    .filter(|existing| existing.credentials.route_id == credentials.route_id)
                {
                    existing.endpoint = endpoint;
                } else {
                    *state = Some(ReceiveState {
                        credentials: credentials.clone(),
                        endpoint,
                        replay: ReplayWindow::default(),
                    });
                }
            } else {
                *state = None;
            }
        }
    }
    pub fn channel_id(&self) -> Option<&str> {
        self.credentials
            .as_ref()
            .map(|value| value.channel_id.as_str())
    }
    pub async fn keep_alive(&mut self) -> Result<()> {
        self.send(None, 0, 0, b"").await
    }
    pub async fn send(
        &mut self,
        channel: Option<u64>,
        voice_seq: u32,
        timestamp: u32,
        opus: &[u8],
    ) -> Result<()> {
        let Some((credentials, endpoint)) = self.credentials.as_ref().zip(self.endpoint) else {
            return Ok(());
        };
        if channel.is_some_and(|key| key != voice::channel_key(&credentials.channel_id)) {
            return Ok(());
        }
        let packet = voice::encode(credentials, self.sequence, voice_seq, timestamp, opus)?;
        self.sequence = self
            .sequence
            .checked_add(1)
            .ok_or_else(|| anyhow::anyhow!("voice sequence exhausted"))?;
        self.udp.send_to(&packet, endpoint).await?;
        Ok(())
    }
}
impl Drop for State {
    fn drop(&mut self) {
        self.receiver.abort();
    }
}
