use super::{DeviceRefresh, UiState, apply_refresh, select, sync_indexes};

use vnox_client::audio::capture::devices::DeviceEntry;
use vnox_client::audio::capture::devices::DeviceLists;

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
