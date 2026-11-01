//! Bridges the persisted device ids and the positions of the settings pickers.
use vnox_client::audio::devices::{self, filter};

use super::state::UiState;
use std::sync::mpsc::{self, Receiver, TryRecvError};
use vnox_client::audio::DeviceLists;

/// One in-flight enumeration. Only owned device descriptions cross the thread boundary.
#[derive(Default)]
pub struct DeviceRefresh {
    pending: Option<Receiver<anyhow::Result<DeviceLists>>>,
}

impl DeviceRefresh {
    /// Starts an enumeration unless the previous request is still pending.
    pub fn request(&mut self) {
        self.start(devices::enumerate);
    }

    fn start(&mut self, enumerate: impl FnOnce() -> anyhow::Result<DeviceLists> + Send + 'static) {
        if self.pending.is_some() {
            return;
        }
        let (sender, receiver) = mpsc::channel();
        match std::thread::Builder::new()
            .name("audio-device-refresh".into())
            .spawn(move || {
                let _ = sender.send(enumerate());
            }) {
            Ok(_) => self.pending = Some(receiver),
            Err(error) => tracing::warn!(%error, "cannot start audio device refresh"),
        }
    }

    /// Polls without waiting. Errors keep the last usable list and allow another request.
    pub fn take_ready(&mut self) -> Option<anyhow::Result<DeviceLists>> {
        let result = match self.pending.as_ref()?.try_recv() {
            Ok(result) => result,
            Err(TryRecvError::Empty) => return None,
            Err(TryRecvError::Disconnected) => Err(anyhow::anyhow!("audio device worker stopped")),
        };
        self.pending = None;
        Some(result)
    }
}

/// Recomputes the picker positions from the persisted ids and the last enumeration.
pub fn sync_indexes(ui: &mut UiState) {
    ui.mic_device = filter::index_for_id(&ui.device_lists.input, &ui.mic_device_id);
    ui.output_device = filter::index_for_id(&ui.device_lists.output, &ui.output_device_id);
}

/// Applies a finished enumeration using the current selection, not a worker snapshot.
pub fn apply_refresh(ui: &mut UiState, lists: DeviceLists) {
    ui.device_lists = lists;
    sync_indexes(ui);
}

/// Applies picker positions chosen by the person, storing the matching stable ids.
pub fn select(ui: &mut UiState, input_index: usize, output_index: usize) {
    ui.mic_device_id = filter::id_for_index(&ui.device_lists.input, input_index);
    ui.output_device_id = filter::id_for_index(&ui.device_lists.output, output_index);
    sync_indexes(ui);
}

#[cfg(test)]
mod tests {
    use super::*;
    use vnox_client::audio::devices::{DeviceEntry, DeviceLists};

    fn entry(id: &str, label: &str) -> DeviceEntry {
        DeviceEntry {
            id: id.into(),
            label: label.into(),
        }
    }

    fn state() -> UiState {
        UiState {
            device_lists: DeviceLists {
                input: vec![entry("a", "Mic A"), entry("b", "Mic B")],
                output: vec![entry("x", "Out X")],
            },
            ..Default::default()
        }
    }

    #[test]
    fn selection_is_stored_by_id_and_survives_list_changes() {
        let mut ui = state();
        select(&mut ui, 2, 1);
        assert_eq!((ui.mic_device_id.as_str(), ui.mic_device), ("b", 2));
        assert_eq!((ui.output_device_id.as_str(), ui.output_device), ("x", 1));
        // A new device appears before the saved one; the choice follows the id.
        ui.device_lists.input.insert(0, entry("new", "Aaa"));
        sync_indexes(&mut ui);
        assert_eq!(ui.mic_device, 3);
    }

    #[test]
    fn missing_device_falls_back_to_default_position() {
        let mut ui = state();
        ui.mic_device_id = "unplugged".into();
        sync_indexes(&mut ui);
        assert_eq!(ui.mic_device, 0);
    }

    #[test]
    fn slow_refresh_is_nonblocking_and_coalesces_requests() {
        let mut refresh = DeviceRefresh::default();
        let (release, wait) = std::sync::mpsc::channel();
        refresh.start(move || {
            wait.recv().unwrap();
            Ok(state().device_lists)
        });
        assert!(refresh.take_ready().is_none());
        refresh.start(|| panic!("a second enumeration must not start"));
        release.send(()).unwrap();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        let lists = loop {
            if let Some(result) = refresh.take_ready() {
                break result.unwrap();
            }
            assert!(std::time::Instant::now() < deadline);
            std::thread::yield_now();
        };
        assert_eq!(lists.input[1].id, "b");
        assert!(refresh.pending.is_none());
    }

    #[test]
    fn failed_refresh_can_be_retried() {
        let mut refresh = DeviceRefresh::default();
        let (sender, receiver) = std::sync::mpsc::channel();
        sender.send(Err(anyhow::anyhow!("unavailable"))).unwrap();
        refresh.pending = Some(receiver);
        assert!(refresh.take_ready().unwrap().is_err());
        assert!(refresh.pending.is_none());
        refresh.start(|| Ok(DeviceLists::default()));
        assert!(refresh.pending.is_some());
    }

    #[test]
    fn applying_refresh_uses_the_latest_device_selection() {
        let mut ui = state();
        select(&mut ui, 1, 1);
        // The person changes the picker while enumeration is still running.
        select(&mut ui, 2, 0);
        let mut lists = state().device_lists;
        lists.input.reverse();
        apply_refresh(&mut ui, lists);
        assert_eq!(ui.mic_device_id, "b");
        assert_eq!(ui.mic_device, 1);
        assert_eq!(ui.output_device, 0);
    }
}
