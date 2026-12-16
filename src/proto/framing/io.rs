//! Session frame reader. Frames travel inside the TLS 1.3 stream, so there is no per frame
//! encryption and no wire sequence number: TLS gives ordered delivery and every request has
//! its own request_id.
use anyhow::Result;

use super::RawPacket;

/// A dedicated reader retains partial frames across command/timer selection.
/// Dropping a session cancels its reader and releases the socket half.
pub struct Reader {
    receiver: tokio::sync::mpsc::Receiver<Result<RawPacket>>,
    task: tokio::task::JoinHandle<()>,
}
impl Reader {
    pub fn new(mut stream: impl tokio::io::AsyncRead + Unpin + Send + 'static) -> Self {
        let (sender, receiver) = tokio::sync::mpsc::channel(32);
        let task = tokio::spawn(async move {
            loop {
                let result = super::read(&mut stream).await;
                let failed = result.is_err();
                if sender.send(result).await.is_err() || failed {
                    break;
                }
            }
        });
        Self { receiver, task }
    }
    pub async fn next(&mut self) -> Result<RawPacket> {
        self.receiver
            .recv()
            .await
            .ok_or_else(|| anyhow::anyhow!("gateway reader stopped"))?
    }
}
impl Drop for Reader {
    fn drop(&mut self) {
        self.task.abort();
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/net/framing/io/tests.rs"]
mod tests;
