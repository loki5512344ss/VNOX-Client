use crate::proto::wire;
use anyhow::{Result, anyhow};
use tokio::sync::mpsc;

use crate::proto::payloads::{
    ErrorPayload, PID_ATTACHMENT_RESULT, PID_DISCONNECT, PID_ERROR, PID_PONG, PongPayload,
};
use crate::proto::types::NetEvent;

pub async fn handle(pid: u16, payload: &[u8], tx: &mpsc::Sender<NetEvent>) -> Result<()> {
    match pid {
        PID_ATTACHMENT_RESULT => {
            let _ = tx
                .send(NetEvent::AttachmentResult(wire::decode(payload)?))
                .await;
        }
        PID_PONG => {
            let p: PongPayload = wire::decode(payload)?;
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_millis() as i64;
            let rtt_ms = (now - p.timestamp).max(0) as u32;
            let _ = tx.send(NetEvent::LatencyUpdate { rtt_ms }).await;
        }
        PID_ERROR => {
            let p: ErrorPayload = wire::decode(payload)?;
            let _ = tx
                .send(NetEvent::Error {
                    code: p.code,
                    message: p.message,
                })
                .await;
        }
        PID_DISCONNECT => return Err(anyhow!("server disconnected")),
        _ => {}
    }
    Ok(())
}
