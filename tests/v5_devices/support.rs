use tokio::io::DuplexStream;
use vnox_client::crypto::identity::Identity;
use vnox_client::net::dm::devices::{Negotiated, State};
use vnox_client::proto::framing;
use vnox_client::proto::types::{NetCommand, NetEvent};
use vnox_client::proto::v5::{ClientFrame, ServerFrame, server_frame};
use vnox_client::util::encoding::hex;

pub const ACCOUNT_ID: &str = "87654321-4321-4321-8321-cba987654321";
pub const PEER_ACCOUNT_ID: &str = "22222222-2222-4222-8222-222222222222";
pub const DELIVERY_ID: &str = "44444444-4444-4444-8444-444444444444";

pub fn device_id() -> String {
    "ab".repeat(32)
}

pub fn proof_for(identity: &Identity) -> Vec<u8> {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs() as i64;
    let claims = serde_json::json!({
        "version": 1,
        "issuer": uuid::Uuid::new_v4().to_string(),
        "subject": uuid::Uuid::new_v4().to_string(),
        "public_key": identity.pubkey_hex,
        "issued_at": now,
        "expires_at": now + 600,
        "audience": "vnox-gateway",
    });
    serde_json::to_vec(&serde_json::json!({
        "claims": hex::encode(&serde_json::to_vec(&claims).unwrap()),
        "signature": "ab".repeat(64),
    }))
    .unwrap()
}

pub struct Harness {
    state: State,
    client: DuplexStream,
    server: DuplexStream,
    seq: u32,
}

impl Harness {
    pub fn new() -> Self {
        let (client, server) = tokio::io::duplex(1 << 16);
        Self {
            state: State::new(),
            client,
            server,
            seq: 0,
        }
    }

    pub async fn send(&mut self, command: &NetCommand) -> ClientFrame {
        let (events, _receiver) = tokio::sync::mpsc::channel(8);
        self.state
            .write_command(
                Negotiated::all(),
                &mut self.client,
                &mut self.seq,
                command,
                &events,
            )
            .await
            .unwrap();
        framing::read_client_frame(&mut self.server).await.unwrap()
    }

    pub async fn respond(&mut self, request_id: u64, body: server_frame::Body) -> NetEvent {
        framing::send_server_frame(
            &mut self.server,
            &ServerFrame {
                request_id,
                body: Some(body),
            },
        )
        .await
        .unwrap();
        let packet = framing::read(&mut self.client).await.unwrap();
        self.state.incoming(&packet).expect("correlated response")
    }
}
