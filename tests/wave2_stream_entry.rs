//! #26 source contracts. These do not establish transport/runtime correctness.
fn source(path: &str) -> String {
    std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(path))
        .unwrap_or_else(|error| panic!("required source {path}: {error}"))
        .split_whitespace()
        .collect()
}

#[test]
fn voice_room_watch_contract_carries_stable_string_ids() {
    let types = source("src/ui/slint/common/types/structs.slint");
    let item = types
        .split_once("structBroadcastItem{")
        .expect("BroadcastItem required")
        .1
        .split('}')
        .next()
        .unwrap();
    assert!(item.contains("id:string") && item.contains("name:string"));
    assert!(
        source("src/ui/slint/main.slint").contains("BroadcastItem"),
        "export broadcast model to Rust"
    );
    let state = source("src/ui/slint/voice/voice-state.slint");
    assert!(state.contains("property<[BroadcastItem]>broadcasts;"));
    assert!(state.contains("callbackwatch-broadcast(string);"));
    let room = source("src/ui/slint/voice/room/voice-panel.slint");
    let list = if room.contains("BroadcastList{") {
        source("src/ui/slint/voice/room/broadcast-list.slint")
    } else {
        room
    };
    assert!(list.contains("VoiceState.broadcasts"));
    assert!(
        list.contains("VoiceState.watch-broadcast(stream.id)"),
        "room action forwards stream.id, never a changing list index"
    );
}

#[test]
fn remote_watch_reuses_viewer_and_validates_id_before_teardown() {
    let native = source("src/ui/voice/share/native/mod.rs");
    assert!(
        native.contains("on_watch_broadcast("),
        "native room callback must be wired"
    );
    let broadcast = source("src/ui/voice/share/native/broadcast.rs");
    assert!(broadcast.contains("fnwatch(&self,id:&str)"));
    let watch = broadcast
        .split_once("fnwatch(&self,id:&str)")
        .unwrap()
        .1
        .split("fnstop_viewing")
        .next()
        .unwrap();
    let stop = watch
        .find("self.stop_viewing()")
        .expect("retain existing viewer cleanup path");
    let before_stop = &watch[..stop];
    assert!(
        before_stop.contains(".find(") && before_stop.contains("id"),
        "resolve stable ID against currently available shares before stopping viewer"
    );
    assert!(
        before_stop.contains("return"),
        "unknown/disappeared ID must leave current viewer intact"
    );
    assert!(!watch.contains("get_broadcast_index"));
    assert!(
        watch.contains("self.viewer.show()"),
        "reuse existing ScreenViewerWindow"
    );
    assert!(!watch.contains("ScreenViewerWindow::new") && !watch.contains("self.window.show()"));
    let tick = source("src/ui/voice/share/native/tick.rs");
    assert!(tick.contains("VoiceState") && tick.contains("set_broadcasts("));
    assert!(!tick.contains("self.window.set_broadcasts("));
}

#[test]
fn native_gateway_rejection_surfaces_viewer_error_in_voice_room() {
    let native = source("src/ui/voice/share/native/mod.rs");
    let reject = native
        .split_once("pubfnreject(error:&str)")
        .expect("native gateway rejection entry")
        .1
        .split("enumEvent")
        .next()
        .unwrap();
    assert!(
        reject.contains("controller.set_error(error)"),
        "retain gateway error reporting"
    );
    let capture = source("src/ui/voice/share/native/capture.rs");
    let set_error = capture
        .split_once("fnset_error(&self,error:&str)")
        .expect("native error helper")
        .1
        .split("fnclear_error")
        .next()
        .unwrap();
    let shared_propagation = set_error.contains("set_broadcast_error(")
        && set_error.contains("main")
        && set_error.contains("error");
    let reject_propagation =
        reject.contains("viewing.borrow().is_some()") && reject.contains("watch_error(");
    assert!(
        shared_propagation || reject_propagation,
        "gateway rejection during viewing must reach VoiceState.broadcast-error, not only the hidden capture picker"
    );
}

#[test]
fn capture_picker_has_no_remote_selector_but_keeps_local_publish_controls() {
    let picker = source("src/ui/slint/voice/share/screen-share-window.slint");
    for removed in [
        "broadcast-index",
        "watch-broadcast",
        "property<[string]>broadcasts",
        "Watchbroadcast",
    ] {
        assert!(
            !picker.contains(removed),
            "remote viewer entry must leave picker: {removed}"
        );
    }
    for retained in [
        "source-index",
        "audio-mode",
        "toggle-broadcast",
        "choose-source",
        "stop-capture",
    ] {
        assert!(
            picker.contains(retained),
            "retain local capture/publication: {retained}"
        );
    }
}
