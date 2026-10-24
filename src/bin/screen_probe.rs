//! Opt-in diagnostic. Never chooses a desktop source without --choose and portal consent.
#[cfg(all(target_os = "linux", feature = "screen-capture"))]
#[tokio::main]
async fn main() -> anyhow::Result<()> {
    use std::time::{Duration, Instant};
    use vnox_client::media::{AudioChoice, CaptureOptions, CaptureSession, audio_sources};
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.as_slice() == ["--list-audio"] {
        for source in audio_sources().await.map_err(anyhow::Error::msg)? {
            println!("{:?}\t{}\t{}", source.kind, source.serial, source.name);
        }
        return Ok(());
    }
    if args.first().map(String::as_str) != Some("--choose") {
        println!(
            "Usage: cargo run --bin screen_probe -- --list-audio\n       cargo run --bin screen_probe -- --choose [--audio-app SERIAL | --audio-system SERIAL]\nChoose explicitly in the portal; this previews for 15 seconds, writes no files and broadcasts nothing."
        );
        return Ok(());
    }
    let audio = match args.as_slice() {
        [_] => AudioChoice::Disabled,
        [_, mode, serial] if mode == "--audio-app" => AudioChoice::Application(serial.parse()?),
        [_, mode, serial] if mode == "--audio-system" => AudioChoice::System(serial.parse()?),
        _ => anyhow::bail!("Invalid options; choose one explicit audio source or omit audio"),
    };
    let session = CaptureSession::choose(CaptureOptions {
        audio,
        ..Default::default()
    })
    .await
    .map_err(anyhow::Error::msg)?;
    let deadline = Instant::now() + Duration::from_secs(15);
    let mut frames = 0u32;
    while Instant::now() < deadline {
        session.check().map_err(anyhow::Error::msg)?;
        if let Some(frame) = session.feed.take_frame() {
            frames += 1;
            if frames == 1 {
                println!(
                    "First local frame: {}×{} RGBA. Nothing is broadcast.",
                    frame.width, frame.height
                );
            }
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    drop(session);
    anyhow::ensure!(frames > 0, "No video frames received");
    println!("Stopped and revoked local capture after {frames} frames.");
    Ok(())
}

#[cfg(not(all(target_os = "linux", feature = "screen-capture")))]
fn main() {
    eprintln!("Native screen capture requires Linux and the screen-capture feature.");
}
