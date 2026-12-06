use crate::media::{AudioChoice, AudioKind, AudioSource};

const MAX_GRAPH_BYTES: usize = 2 * 1024 * 1024;

/// Parse only playback applications and output sinks. Input/microphone nodes
/// never appear in the screen-audio selector.
pub fn parse_audio_sources(json: &[u8], own_pid: u32) -> Result<Vec<AudioSource>, String> {
    if json.len() > MAX_GRAPH_BYTES {
        return Err("Audio source inventory exceeds the supported size.".into());
    }
    let graph: Vec<serde_json::Value> = serde_json::from_slice(json)
        .map_err(|_| "Unable to read PipeWire audio source inventory.".to_string())?;
    let mut result = Vec::new();
    for item in graph {
        if item["type"] != "PipeWire:Interface:Node" {
            continue;
        }
        let props = &item["info"]["props"];
        let kind = match props["media.class"].as_str() {
            Some("Stream/Output/Audio") => AudioKind::Application,
            Some("Audio/Sink") => AudioKind::System,
            _ => continue,
        };
        let pid = number(&props["application.process.id"]);
        let application = props["application.name"].as_str().unwrap_or("");
        let node_name = props["node.name"].as_str().unwrap_or("");
        if pid == Some(u64::from(own_pid))
            || application.to_lowercase().contains("vnox")
            || node_name.to_lowercase().contains("vnox")
        {
            continue;
        }
        let Some(serial) = number(&props["object.serial"]).filter(|serial| *serial > 0) else {
            continue;
        };
        let name = if kind == AudioKind::Application {
            props["application.name"]
                .as_str()
                .or_else(|| props["media.name"].as_str())
        } else {
            props["node.description"].as_str()
        }
        .unwrap_or(node_name)
        .chars()
        .filter(|c| !c.is_control())
        .take(100)
        .collect::<String>();
        if name.trim().is_empty() {
            continue;
        }
        result.push(AudioSource { serial, name, kind });
    }
    result.sort_by(|a, b| a.name.cmp(&b.name).then(a.serial.cmp(&b.serial)));
    let mut seen = std::collections::HashSet::new();
    result.retain(|source| seen.insert(source.serial));
    Ok(result)
}

fn number(value: &serde_json::Value) -> Option<u64> {
    value.as_u64().or_else(|| value.as_str()?.parse().ok())
}

/// Check against a fresh inventory. Missing application audio is an error,
/// never an instruction to use a different endpoint or the system monitor.
pub fn validate_audio_choice(choice: AudioChoice, current: &[AudioSource]) -> Result<(), String> {
    let (serial, kind) = match choice {
        AudioChoice::Disabled => return Ok(()),
        AudioChoice::Application(serial) => (serial, AudioKind::Application),
        AudioChoice::System(serial) => (serial, AudioKind::System),
    };
    if current
        .iter()
        .any(|source| source.serial == serial && source.kind == kind)
    {
        Ok(())
    } else {
        Err("The selected audio source is no longer available. Choose it again; system audio was not enabled.".into())
    }
}

/// Enumerate metadata only. This function does not record or play audio.
#[cfg(target_os = "linux")]
pub async fn audio_sources() -> Result<Vec<AudioSource>, String> {
    use std::{process::Stdio, time::Duration};
    use tokio::{io::AsyncReadExt, process::Command};
    let scan = async {
        let mut child = Command::new("pw-dump")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .kill_on_drop(true)
            .spawn()
            .map_err(|_| "PipeWire source discovery requires pw-dump.".to_string())?;
        let mut bytes = Vec::new();
        child
            .stdout
            .take()
            .ok_or("Audio inventory pipe unavailable.")?
            .take(MAX_GRAPH_BYTES as u64 + 1)
            .read_to_end(&mut bytes)
            .await
            .map_err(|_| "Unable to read audio inventory.".to_string())?;
        if bytes.len() > MAX_GRAPH_BYTES {
            return Err("Audio inventory exceeds the supported size.".into());
        }
        let status = child
            .wait()
            .await
            .map_err(|_| "Audio inventory process failed.".to_string())?;
        if !status.success() {
            return Err("PipeWire audio inventory is unavailable.".into());
        }
        parse_audio_sources(&bytes, std::process::id())
    };
    tokio::time::timeout(Duration::from_secs(3), scan)
        .await
        .map_err(|_| "PipeWire audio source discovery timed out.".to_string())?
}

#[cfg(not(target_os = "linux"))]
pub async fn audio_sources() -> Result<Vec<AudioSource>, String> {
    Err("Application-audio selection is not implemented on this platform yet.".into())
}

#[cfg(test)]
mod tests {
    include!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/unit/media__sources__tests.rs"
    ));
}
