
use super::{AudioChoice, AudioKind, AudioSource, parse_audio_sources, validate_audio_choice};

fn node(class: &str, serial: u64, pid: u32, name: &str) -> serde_json::Value {
    serde_json::json!({"type":"PipeWire:Interface:Node","info":{"props":{
        "media.class":class,"object.serial":serial,"application.process.id":pid,
        "application.name":name,"node.description":name,"node.name":name
    }}})
}

#[test]
fn inventory_excludes_microphones_own_audio_and_unstable_ids() {
    let graph = serde_json::to_vec(&vec![
        node("Stream/Output/Audio", 10, 100, "Game"),
        node("Audio/Source", 11, 200, "Microphone"),
        node("Stream/Output/Audio", 12, 999, "Own capture"),
        node("Stream/Output/Audio", 13, 1, "Vnox playback"),
        node("Audio/Sink", 14, 1, "Headphones"),
        node("Stream/Output/Audio", 0, 2, "No serial"),
    ])
    .unwrap();
    let sources = parse_audio_sources(&graph, 999).unwrap();
    assert_eq!(
        sources
            .iter()
            .map(|source| source.serial)
            .collect::<Vec<_>>(),
        vec![10, 14]
    );
}

#[test]
fn unavailable_application_never_becomes_system_capture() {
    let system = AudioSource {
        serial: 14,
        name: "Headphones".into(),
        kind: AudioKind::System,
    };
    assert!(
        validate_audio_choice(AudioChoice::Application(99), std::slice::from_ref(&system)).is_err()
    );
    assert!(
        validate_audio_choice(AudioChoice::Application(14), std::slice::from_ref(&system)).is_err()
    );
    assert!(validate_audio_choice(AudioChoice::System(14), &[system]).is_ok());
    assert!(validate_audio_choice(AudioChoice::Disabled, &[]).is_ok());
}
