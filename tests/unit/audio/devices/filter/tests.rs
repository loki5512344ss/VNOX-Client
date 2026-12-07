use super::{
    DeviceEntry, RawDevice, id_for_index, index_for_id, migrate_legacy_index, pretty_name,
    visible_devices,
};

fn raw(id: &str, name: &str) -> RawDevice {
    RawDevice {
        id: id.into(),
        name: name.into(),
    }
}

fn typical_alsa() -> Vec<RawDevice> {
    vec![
        raw(
            "null",
            "Discard all samples (playback) or generate zero samples (capture)",
        ),
        raw(
            "lavrate",
            "Rate Converter Plugin Using Libav/FFmpeg Library",
        ),
        raw(
            "samplerate",
            "Rate Converter Plugin Using Samplerate Library",
        ),
        raw("speexrate", "Rate Converter Plugin Using Speex Resampler"),
        raw("jack", "JACK Audio Connection Kit"),
        raw("oss", "Open Sound System"),
        raw("pipewire", "PipeWire Sound Server"),
        raw("pulse", "PulseAudio Sound Server"),
        raw(
            "default",
            "Default ALSA Output (currently PipeWire Media Server)",
        ),
        raw("sysdefault", "Default Audio Device"),
        raw("sysdefault:CARD=PCH", "HDA Intel PCH, ALC3254 Analog"),
        raw("front:CARD=PCH,DEV=0", "HDA Intel PCH, ALC3254 Analog"),
        raw("surround51:CARD=PCH,DEV=0", "HDA Intel PCH, ALC3254 Analog"),
        raw("hdmi:CARD=NVidia,DEV=0", "HDA NVidia, HDMI 0"),
        raw("dmix:CARD=PCH,DEV=0", "HDA Intel PCH, ALC3254 Analog"),
        raw("usbstream:CARD=PCH", "HDA Intel PCH"),
        raw("hw:CARD=PCH,DEV=0", "HDA Intel PCH, ALC3254 Analog"),
        raw("plughw:CARD=PCH,DEV=0", "HDA Intel PCH, ALC3254 Analog"),
        raw("hw:CARD=NVidia,DEV=3", "HDA NVidia, HDMI 0"),
        raw("plughw:CARD=NVidia,DEV=3", "HDA NVidia, HDMI 0"),
    ]
}

fn labels(entries: &[DeviceEntry]) -> Vec<&str> {
    entries.iter().map(|e| e.label.as_str()).collect()
}

#[test]
fn pseudo_devices_are_removed_and_hardware_and_servers_stay() {
    let entries = visible_devices(&typical_alsa(), true);
    assert_eq!(
        labels(&entries),
        vec![
            "PipeWire",
            "PulseAudio",
            "HDA Intel PCH, ALC3254 Analog",
            "HDA NVidia, HDMI 0"
        ]
    );
    for junk in ["Discard", "Rate Converter", "JACK", "Open Sound"] {
        assert!(entries.iter().all(|e| !e.label.contains(junk)));
    }
}

#[test]
fn best_alias_of_each_endpoint_wins() {
    let entries = visible_devices(&typical_alsa(), true);
    let ids: Vec<_> = entries.iter().map(|e| e.id.as_str()).collect();
    assert!(ids.contains(&"sysdefault:CARD=PCH"));
    assert!(ids.contains(&"hdmi:CARD=NVidia,DEV=0"));
    assert!(!ids.iter().any(|id| id.starts_with("hw:")));
}

#[test]
fn plughw_is_preferred_over_raw_hw_when_nothing_better_exists() {
    let entries = visible_devices(
        &[
            raw("hw:CARD=USB,DEV=0", "Blue Yeti, USB Audio"),
            raw("plughw:CARD=USB,DEV=0", "Blue Yeti, USB Audio"),
        ],
        true,
    );
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].id, "plughw:CARD=USB,DEV=0");
}

#[test]
fn plugin_descriptions_are_hidden_even_under_card_like_ids() {
    let entries = visible_devices(
        &[raw(
            "hw:CARD=Weird,DEV=0",
            "Rate Converter Plugin Using Foo",
        )],
        true,
    );
    assert!(entries.is_empty());
}

#[test]
fn names_lose_technical_tails_and_extra_whitespace() {
    assert_eq!(pretty_name("  Speakers   (ALSA) "), "Speakers");
    assert_eq!(pretty_name("Headset  Mic"), "Headset Mic");
}

#[test]
fn other_backends_keep_real_devices_and_drop_empty_names() {
    let entries = visible_devices(
        &[
            raw("{0.0.0}.{abc}", "Speakers (Realtek)"),
            raw("{0.0.0}.{def}", ""),
            raw("{0.0.0}.{ghi}", "Headphones"),
        ],
        false,
    );
    assert_eq!(labels(&entries), vec!["Headphones", "Speakers (Realtek)"]);
}

#[test]
fn list_is_sorted_case_insensitively_after_servers() {
    let entries = visible_devices(
        &[
            raw("sysdefault:CARD=b", "beta card"),
            raw("sysdefault:CARD=a", "Alpha card"),
            raw("pulse", "PulseAudio Sound Server"),
        ],
        true,
    );
    assert_eq!(
        labels(&entries),
        vec!["PulseAudio", "Alpha card", "beta card"]
    );
}

#[test]
fn saved_ids_resolve_to_indexes_and_back() {
    let entries = visible_devices(&typical_alsa(), true);
    let id = "sysdefault:CARD=PCH";
    let index = index_for_id(&entries, id);
    assert_eq!(index, 3);
    assert_eq!(id_for_index(&entries, index), id);
    assert_eq!(index_for_id(&entries, "hw:CARD=Gone,DEV=0"), 0);
    assert_eq!(index_for_id(&entries, ""), 0);
    assert_eq!(id_for_index(&entries, 0), "");
    assert_eq!(id_for_index(&entries, 99), "");
}

#[test]
fn legacy_index_selection_migrates_by_name() {
    let entries = visible_devices(&typical_alsa(), true);
    let legacy = vec![
        "Discard all samples (playback) or generate zero samples (capture)".to_string(),
        "HDA Intel PCH, ALC3254 Analog".to_string(),
    ];
    assert_eq!(
        migrate_legacy_index(&legacy, 2, &entries),
        "sysdefault:CARD=PCH"
    );
    // A legacy choice of a removed pseudo-device falls back to the default.
    assert_eq!(migrate_legacy_index(&legacy, 1, &entries), "");
    assert_eq!(migrate_legacy_index(&legacy, 0, &entries), "");
    assert_eq!(migrate_legacy_index(&legacy, 9, &entries), "");
}
