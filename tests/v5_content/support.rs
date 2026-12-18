use tokio::io::DuplexStream;
use tokio::sync::mpsc;
use vnox_client::net::dm::devices::Negotiated;
use vnox_client::net::typed::State;
use vnox_client::proto::framing;
use vnox_client::proto::types::{NetCommand, NetEvent};
use vnox_client::proto::v5::{ClientFrame, Error, ErrorCode, ServerFrame, server_frame};

pub struct Harness {
    pub state: State,
    pub client: DuplexStream,
    pub server: DuplexStream,
    pub seq: u32,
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
        let (events, _rx) = mpsc::channel(8);
        let handled = self
            .state
            .write_command(
                Negotiated::all(),
                &mut self.client,
                &mut self.seq,
                command,
                &events,
            )
            .await
            .unwrap();
        assert!(handled, "{command:?} must use a typed v5 body");
        framing::read_client_frame(&mut self.server).await.unwrap()
    }

    pub async fn send_profile(&mut self, proof: Vec<u8>) -> ClientFrame {
        vnox_client::net::typed::write_update_profile(&mut self.client, &mut self.seq, proof)
            .await
            .unwrap();
        framing::read_client_frame(&mut self.server).await.unwrap()
    }

    pub async fn respond(&mut self, request_id: u64, body: server_frame::Body) -> Option<NetEvent> {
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
        self.state.incoming(&packet)
    }

    pub async fn respond_error(
        &mut self,
        request_id: u64,
        code: ErrorCode,
        message: &str,
    ) -> Option<NetEvent> {
        self.respond(
            request_id,
            server_frame::Body::Error(Error {
                code: code as i32,
                message: message.into(),
                ..Default::default()
            }),
        )
        .await
    }

    pub async fn respond_raw_error(
        &mut self,
        request_id: u64,
        code: i32,
        message: &str,
    ) -> Option<NetEvent> {
        self.respond(
            request_id,
            server_frame::Body::Error(Error {
                code,
                message: message.into(),
                ..Default::default()
            }),
        )
        .await
    }
}
