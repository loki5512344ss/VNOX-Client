/// Keep the app-owned message semantic until render; diagnostic arguments remain untouched.
pub(in crate::ui) fn media_message(error: &str) -> crate::ui::i18n::Message {
    use crate::ui::i18n::Message;
    match error {
        "Broadcast authorization timed out" => {
            Message::with("Screen share authorization timed out", vec![])
        }
        "Broadcast connection timed out" => {
            Message::with("Screen share connection timed out", vec![])
        }
        "WebRTC connection timed out" => Message::with("WebRTC connection timed out", vec![]),
        "Audio source inventory exceeds the supported size." => {
            Message::with("Audio source inventory exceeds the supported size.", vec![])
        }
        "Unable to read PipeWire audio source inventory." => {
            Message::with("Unable to read PipeWire audio source inventory.", vec![])
        }
        "The selected audio source is no longer available. Choose it again; system audio was not enabled." => {
            Message::with(
                "The selected audio source is no longer available. Choose it again; system audio was not enabled.",
                vec![],
            )
        }
        "PipeWire source discovery requires pw-dump." => {
            Message::with("PipeWire source discovery requires pw-dump.", vec![])
        }
        "Audio inventory pipe unavailable." => {
            Message::with("Audio inventory pipe unavailable.", vec![])
        }
        "Unable to read audio inventory." => {
            Message::with("Unable to read audio inventory.", vec![])
        }
        "Audio inventory exceeds the supported size." => {
            Message::with("Audio inventory exceeds the supported size.", vec![])
        }
        "Audio inventory process failed." => {
            Message::with("Audio inventory process failed.", vec![])
        }
        "PipeWire audio inventory is unavailable." => {
            Message::with("PipeWire audio inventory is unavailable.", vec![])
        }
        "PipeWire audio source discovery timed out." => {
            Message::with("PipeWire audio source discovery timed out.", vec![])
        }
        "Application-audio selection is not implemented on this platform yet." => Message::with(
            "Application-audio selection is not implemented on this platform yet.",
            vec![],
        ),
        "Preview must fit within 1920×1080 at 1–30 frames/s." => Message::with(
            "Preview must fit within 1920×1080 at 1–30 frames/s.",
            vec![],
        ),
        "Invalid preview frame dimensions or payload." => {
            Message::with("Invalid preview frame dimensions or payload.", vec![])
        }
        "Desktop portal offers no screen or window sources" => {
            Message::with("Desktop portal offers no screen or window sources", vec![])
        }
        "Portal omitted session handle" => Message::with("Portal omitted session handle", vec![]),
        "Portal omitted video stream" => Message::with("Portal omitted video stream", vec![]),
        "Choose exactly one screen or window" => {
            Message::with("Choose exactly one screen or window", vec![])
        }
        "D-Bus has no unique name" => Message::with("D-Bus has no unique name", vec![]),
        "Portal response stream ended" => Message::with("Portal response stream ended", vec![]),
        "Screen selection cancelled" => Message::with("Screen selection cancelled", vec![]),
        "Desktop portal rejected capture" => {
            Message::with("Desktop portal rejected capture", vec![])
        }
        "Missing portal session" => Message::with("Missing portal session", vec![]),
        "Selected audio source produced no samples. Capture stopped; no fallback source was enabled." => {
            Message::with(
                "Selected audio source produced no samples. Capture stopped; no fallback source was enabled.",
                vec![],
            )
        }
        "Capture source closed. Choose it again to resume." => {
            Message::with("Capture source closed. Choose it again to resume.", vec![])
        }
        "Missing video caps" => Message::with("Missing video caps", vec![]),
        "Unbounded or invalid video frame" => {
            Message::with("Unbounded or invalid video frame", vec![])
        }
        "Missing video buffer" => Message::with("Missing video buffer", vec![]),
        "Invalid video stride" => Message::with("Invalid video stride", vec![]),
        "Select an available audio source first." => {
            Message::with("Select an available audio source first.", vec![])
        }
        "No frames received. Capture stopped; select the source again." => Message::with(
            "No frames received. Capture stopped; select the source again.",
            vec![],
        ),
        _ => {
            if let Some(name) = error
                .strip_prefix("Missing GStreamer plugin: ")
                .and_then(|tail| tail.strip_suffix(". Install the PipeWire and base plugins."))
            {
                Message::with(
                    "Missing GStreamer plugin: {name}. Install the PipeWire and base plugins.",
                    vec![("name", name.into())],
                )
            } else if let Some(detail) = error.strip_prefix("Capture stopped: ") {
                Message::with("Capture stopped: {error}", vec![("error", detail.into())])
            } else {
                Message::with("Capture failed: {error}", vec![("error", error.into())])
            }
        }
    }
}

#[cfg(test)]
#[path = "../../../../tests/unit/ui/media/message_tests.rs"]
mod message_tests;
