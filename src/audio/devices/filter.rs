//! Pure device-list policy: which enumerated audio devices a person should see.
//!
//! ALSA enumerates dozens of PCM "devices" that are plugins or routing aliases
//! (`null`, `lavrate`, `jack`, `oss`, `surround51:...`, `dmix:...`). Offering them in a
//! picker is noise at best and a silent-microphone trap at worst. This module keeps the
//! system default, the sound servers (PipeWire, PulseAudio) and one entry per real
//! hardware endpoint, with readable names. It does not touch any audio API, so it is
//! fully unit-testable.

use std::cmp::Ordering;

/// A device as reported by the audio backend, before any filtering.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawDevice {
    /// Stable backend identifier (ALSA PCM name such as `sysdefault:CARD=PCH`).
    pub id: String,
    /// Human readable first line of the backend description.
    pub name: String,
}

/// A device that survived filtering and is offered to the user.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeviceEntry {
    /// Stable backend identifier; this is what gets persisted.
    pub id: String,
    /// Display name shown in the picker.
    pub label: String,
}

/// How an ALSA PCM identifier should be treated.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Class {
    /// `pipewire` or `pulse` sound server plugin.
    Server(u8),
    /// A real endpoint; the number is its preference among aliases of the same endpoint.
    Hardware(u8),
    /// Plugins, converters, routing aliases and the default alias itself.
    Hidden,
}

const PRIORITY_HDMI: u8 = 3;
const PRIORITY_SYSDEFAULT: u8 = 3;
const PRIORITY_PLUGHW: u8 = 2;
const PRIORITY_HW: u8 = 1;

/// Splits an ALSA PCM id into its prefix and the `CARD=..,DEV=..` selector, if any.
fn split_id(id: &str) -> (&str, Option<(&str, u32)>) {
    let Some((prefix, rest)) = id.split_once(':') else {
        return (id, None);
    };
    let mut card = None;
    let mut dev = 0u32;
    for part in rest.split(',') {
        if let Some(value) = part.strip_prefix("CARD=") {
            card = Some(value);
        } else if let Some(value) = part.strip_prefix("DEV=") {
            dev = value.parse().unwrap_or(0);
        }
    }
    (prefix, card.map(|card| (card, dev)))
}

fn classify_alsa(id: &str) -> Class {
    let (prefix, selector) = split_id(id);
    match (prefix, selector) {
        ("pipewire", None) => Class::Server(0),
        ("pulse", None) => Class::Server(1),
        ("hdmi", Some(_)) => Class::Hardware(PRIORITY_HDMI),
        ("sysdefault", Some(_)) => Class::Hardware(PRIORITY_SYSDEFAULT),
        ("plughw", Some(_)) => Class::Hardware(PRIORITY_PLUGHW),
        ("hw", Some(_)) => Class::Hardware(PRIORITY_HW),
        _ => Class::Hidden,
    }
}

/// Descriptions of known plugin pseudo-devices that must never be listed, whatever their id.
fn looks_like_plugin(name: &str) -> bool {
    const MARKERS: [&str; 10] = [
        "discard all samples",
        "rate converter",
        "plugin",
        "jack audio connection kit",
        "open sound system",
        "direct sample mixing",
        "direct sample snooping",
        "hardware device with all software conversions",
        "sound server",
        "default alsa",
    ];
    let lowered = name.to_lowercase();
    MARKERS.iter().any(|marker| lowered.contains(marker))
}

/// Removes technical tails and collapses whitespace in a backend device name.
pub fn pretty_name(raw: &str) -> String {
    let mut name = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    for tail in [" (ALSA)", " (alsa)", " (Default Audio Device)"] {
        if let Some(stripped) = name.strip_suffix(tail) {
            name = stripped.trim_end().to_string();
        }
    }
    name
}

fn server_label(id: &str) -> &'static str {
    if id == "pipewire" {
        "PipeWire"
    } else {
        "PulseAudio"
    }
}

fn compare_labels(a: &str, b: &str) -> Ordering {
    a.to_lowercase()
        .cmp(&b.to_lowercase())
        .then_with(|| a.cmp(b))
}

/// Filters `raw` down to the devices worth showing and returns them sorted: sound servers
/// first, then hardware alphabetically. Several aliases of one endpoint collapse into the
/// most convenient one, and equal display names never appear twice.
///
/// `alsa` selects the ALSA policy; other backends only drop empty names, because their
/// device lists are already limited to real endpoints.
pub fn visible_devices(raw: &[RawDevice], alsa: bool) -> Vec<DeviceEntry> {
    struct Candidate {
        entry: DeviceEntry,
        server: Option<u8>,
        priority: u8,
        endpoint: Option<(String, u32)>,
        hdmi: bool,
    }

    let mut candidates: Vec<Candidate> = Vec::new();
    for device in raw {
        let name = pretty_name(&device.name);
        if device.id.is_empty() && name.is_empty() {
            continue;
        }
        let class = if alsa {
            classify_alsa(&device.id)
        } else {
            Class::Hardware(PRIORITY_SYSDEFAULT)
        };
        let (server, priority) = match class {
            Class::Hidden => continue,
            Class::Server(order) => (Some(order), PRIORITY_SYSDEFAULT),
            Class::Hardware(priority) => (None, priority),
        };
        if server.is_none() && (name.is_empty() || (alsa && looks_like_plugin(&name))) {
            continue;
        }
        let (prefix, selector) = split_id(&device.id);
        let label = match server {
            Some(_) => server_label(&device.id).to_string(),
            None => name,
        };
        candidates.push(Candidate {
            entry: DeviceEntry {
                id: device.id.clone(),
                label,
            },
            server,
            priority,
            endpoint: selector.map(|(card, dev)| (card.to_string(), dev)),
            hdmi: prefix == "hdmi",
        });
    }

    // One entry per physical endpoint: the best alias wins. `hdmi:` endpoints are numbered in
    // their own space, so they never collapse into `hw:` aliases of the same card.
    let mut chosen: Vec<Candidate> = Vec::new();
    for candidate in candidates {
        let same = |other: &Candidate| {
            candidate.server.is_some() && other.server == candidate.server
                || candidate.endpoint.is_some()
                    && other.endpoint == candidate.endpoint
                    && other.hdmi == candidate.hdmi
        };
        match chosen.iter().position(same) {
            Some(index) if chosen[index].priority >= candidate.priority => {}
            Some(index) => chosen[index] = candidate,
            None => chosen.push(candidate),
        }
    }

    // Different ids may still read the same to a person (a card's HDMI jack listed as both
    // `hdmi:` and `plughw:`); keep the preferred one.
    let mut unique: Vec<Candidate> = Vec::new();
    for candidate in chosen {
        match unique
            .iter()
            .position(|other| other.entry.label == candidate.entry.label)
        {
            Some(index) if unique[index].priority >= candidate.priority => {}
            Some(index) => unique[index] = candidate,
            None => unique.push(candidate),
        }
    }

    unique.sort_by(|a, b| match (a.server, b.server) {
        (Some(x), Some(y)) => x.cmp(&y),
        (Some(_), None) => Ordering::Less,
        (None, Some(_)) => Ordering::Greater,
        (None, None) => compare_labels(&a.entry.label, &b.entry.label),
    });
    unique.into_iter().map(|c| c.entry).collect()
}

/// Index into the UI list (0 is the system default) for a persisted device id.
/// Unknown or empty ids select the default, so a removed device never breaks audio.
pub fn index_for_id(entries: &[DeviceEntry], saved_id: &str) -> usize {
    if saved_id.is_empty() {
        return 0;
    }
    entries
        .iter()
        .position(|entry| entry.id == saved_id)
        .map_or(0, |position| position + 1)
}

/// Persisted id for a UI list index (0 is the system default and persists as empty).
pub fn id_for_index(entries: &[DeviceEntry], index: usize) -> String {
    index
        .checked_sub(1)
        .and_then(|position| entries.get(position))
        .map(|entry| entry.id.clone())
        .unwrap_or_default()
}

/// Maps a selection saved by older versions (an index into the unfiltered, name-deduplicated
/// list with the default first) to a device id of the new list, matching by device name.
pub fn migrate_legacy_index(
    legacy_names: &[String],
    legacy_index: usize,
    entries: &[DeviceEntry],
) -> String {
    let Some(name) = legacy_index
        .checked_sub(1)
        .and_then(|position| legacy_names.get(position))
    else {
        return String::new();
    };
    let wanted = pretty_name(name);
    entries
        .iter()
        .find(|entry| entry.label == wanted)
        .map(|entry| entry.id.clone())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
