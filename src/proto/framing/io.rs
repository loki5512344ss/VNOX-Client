//! Session frame reader. Frames travel inside the TLS 1.3 stream, so there is no per frame
//! encryption: a dedicated task retains partial frames across command/timer selection and
//! enforces strictly increasing sequence numbers.
use anyhow::{Result, anyhow};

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
            // HELLO was 0 and SESSION was 1.
            let mut expected = 2u32;
            loop {
                let result = super::read(&mut stream).await.and_then(|packet| {
                    if packet.sequence != expected {
                        return Err(anyhow!("replayed or reordered control packet"));
                    }
                    expected = expected
                        .checked_add(1)
                        .ok_or_else(|| anyhow!("session sequence exhausted"))?;
                    Ok(packet)
                });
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
            .ok_or_else(|| anyhow!("gateway reader stopped"))?
    }
}
impl Drop for Reader {
    fn drop(&mut self) {
        self.task.abort();
    }
}

#[cfg(test)]
mod tests {
    include!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/unit/net__framing__io__tests.rs"
    ));
}
