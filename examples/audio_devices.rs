//! Diagnostic inventory only: does not open streams or capture microphone audio.
fn main() -> anyhow::Result<()> {
    let lists = vnox_client::audio::capture::devices::enumerate()?;
    println!("Audio backend: {}", cpal::default_host().id().name());
    for (kind, entries) in [("Input", lists.input), ("Output", lists.output)] {
        println!("{kind}: system default");
        for entry in entries {
            println!("  {} ({})", entry.label, entry.id);
        }
    }
    Ok(())
}
