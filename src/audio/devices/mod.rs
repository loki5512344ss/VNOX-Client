//! Audio device enumeration and opening.
//!
//! The picker shows "System default" followed by the filtered endpoints from
//! [`filter::visible_devices`]. Selections are persisted by stable device id, never by list
//! position, so changing the filter or plugging hardware does not move a saved choice.

pub mod filter;
mod input;
mod output;

pub use filter::{DeviceEntry, RawDevice};
pub use input::open_input;
pub use output::open_output;

use anyhow::Result;
use cpal::traits::{DeviceTrait, HostTrait};

/// Label of the first picker entry, translated by the UI layer.
pub const DEFAULT_LABEL: &str = "System default";

/// Devices offered to the user, filtered and sorted. The system default is implicit and is
/// always position 0 in the UI list, so UI index `n` refers to `entries[n - 1]`.
#[derive(Debug, Default, Clone)]
pub struct DeviceLists {
    pub input: Vec<DeviceEntry>,
    pub output: Vec<DeviceEntry>,
}

impl DeviceLists {
    /// Picker labels with the system default first.
    pub fn input_labels(&self) -> Vec<String> {
        labels(&self.input)
    }

    /// Picker labels with the system default first.
    pub fn output_labels(&self) -> Vec<String> {
        labels(&self.output)
    }
}

fn labels(entries: &[DeviceEntry]) -> Vec<String> {
    std::iter::once(DEFAULT_LABEL.to_string())
        .chain(entries.iter().map(|entry| entry.label.clone()))
        .collect()
}

fn is_alsa(host: &cpal::Host) -> bool {
    host.id().name().eq_ignore_ascii_case("alsa")
}

/// Raw identifier and display name for one device, or `None` when it cannot be described.
pub(crate) fn raw_device(device: &cpal::Device, alsa: bool) -> Option<RawDevice> {
    let description = device.description().ok()?;
    let id = if alsa {
        description.driver().map(str::to_owned)
    } else {
        None
    }
    .or_else(|| device.id().ok().map(|id| id.to_string()))?;
    Some(RawDevice {
        id,
        name: description.name().to_string(),
    })
}

/// Lists the visible input and output devices of the default host.
pub fn enumerate() -> Result<DeviceLists> {
    let host = cpal::default_host();
    let alsa = is_alsa(&host);
    let collect = |devices: Vec<cpal::Device>, input: bool| {
        let raw: Vec<RawDevice> = devices
            .iter()
            .filter_map(|device| raw_device(device, alsa))
            .filter(|device| !input || !device.id.ends_with(".monitor"))
            .collect();
        filter::visible_devices(&raw, alsa)
    };
    Ok(DeviceLists {
        input: collect(host.input_devices()?.collect(), true),
        output: collect(host.output_devices()?.collect(), false),
    })
}

/// Names of the devices in the order older versions listed them (default excluded, names
/// deduplicated). Only used to translate a legacy saved index to a device id.
pub fn legacy_names(input: bool) -> Vec<String> {
    let host = cpal::default_host();
    let devices: Vec<cpal::Device> = if input {
        host.input_devices().map(Iterator::collect)
    } else {
        host.output_devices().map(Iterator::collect)
    }
    .unwrap_or_default();
    let mut names: Vec<String> = Vec::new();
    for device in &devices {
        if let Ok(name) = device.description().map(|d| d.name().to_string())
            && !name.is_empty()
            && !names.contains(&name)
        {
            names.push(name);
        }
    }
    names
}

/// Finds the device with `id` among `devices`, or `None` when it is gone.
pub(crate) fn find_by_id(
    devices: impl Iterator<Item = cpal::Device>,
    id: &str,
    alsa: bool,
) -> Option<cpal::Device> {
    devices
        .into_iter()
        .find(|device| raw_device(device, alsa).is_some_and(|raw| raw.id == id))
}

/// Human readable name of a device for logs and diagnostics.
pub fn device_name(device: &cpal::Device) -> String {
    device
        .description()
        .map(|d| d.name().to_owned())
        .unwrap_or_else(|_| "unknown device".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picker_labels_start_with_the_system_default() {
        let lists = DeviceLists {
            input: vec![DeviceEntry {
                id: "sysdefault:CARD=PCH".into(),
                label: "HDA Intel PCH".into(),
            }],
            output: Vec::new(),
        };
        assert_eq!(
            lists.input_labels(),
            vec!["System default", "HDA Intel PCH"]
        );
        assert_eq!(lists.output_labels(), vec!["System default"]);
    }
}
