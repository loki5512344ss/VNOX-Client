//! Bridges the persisted device ids and the positions of the settings pickers.
use vnox_client::audio::capture::devices;
use vnox_client::audio::capture::devices::filter;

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
    include!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/unit/ui__devices__tests.rs"
    ));
}
