#!/usr/bin/env python3
"""Task11 wiring guards; native callback and persistence checks remain necessary."""
from pathlib import Path
import unittest

ROOT = Path(__file__).resolve().parents[1]


class BackgroundController(unittest.TestCase):
    def test_image_validation_and_save_precede_visible_mode_change(self):
        text = (ROOT / "src/ui/voice_background/bindings.rs").read_text()
        self.assertLess(text.index(".decode()"), text.index(".save(&path)"))
        self.assertLess(text.index(".save(&path)"), text.index("match background"))
        self.assertIn("if persist {", text)
        self.assertIn("reader.limits(limits)", text)
        self.assertIn("metadata.is_file()", text)

    def test_preview_persistence_requires_explicit_opt_in(self):
        text = (ROOT / "examples/ui_preview.rs").read_text()
        self.assertIn('std::env::var("VNOX_PREVIEW_PERSIST_BACKGROUND")', text)
        self.assertIn('.is_ok_and(|value| value == "1")', text)
        self.assertIn("voice_background::wire(&window, persist_background)", text)

    def test_profile_and_own_context_share_all_background_callbacks(self):
        settings = (ROOT / "src/ui/slint/settings/pages/personal/background/tile-background-settings.slint").read_text()
        panel = (ROOT / "src/ui/slint/voice/room/voice-panel.slint").read_text()
        identity = (ROOT / "src/ui/slint/settings/pages/personal/identity-settings.slint").read_text()
        bindings = (ROOT / "src/ui/voice_background/bindings.rs").read_text()
        self.assertIn("TileBackgroundSettings {", panel)
        self.assertIn("TileBackgroundSettings {", identity)
        for name in ["auto", "set-color", "choose-image"]:
            self.assertIn("VoiceState.background-" + name + "(", settings)
            self.assertIn(".on_background_" + name.replace("-", "_") + "(", bindings)
        self.assertIn("if root.member.is_own { background-menu.show(); }", panel)
        self.assertIn("PointerEventButton.right", panel)
        self.assertIn("Key.Menu", panel)
        self.assertIn("Key.F10", panel)

    def test_picker_replaces_path_input_and_has_eight_immediate_color_choices(self):
        settings = (ROOT / "src/ui/slint/settings/pages/personal/background/tile-background-settings.slint").read_text()
        bindings = (ROOT / "src/ui/voice_background/bindings.rs").read_text()
        self.assertNotIn("VoiceState.background-path", settings)
        self.assertEqual(settings.count('border-radius: 13px;'), 8)
        self.assertEqual(settings.count('VoiceState.background-set-color("#'), 8)
        self.assertIn('text <=> VoiceState.background-hex', settings)
        self.assertIn('text: @tr("Choose image..."); labeled: true;', settings)
        self.assertIn('rfd::AsyncFileDialog::new()', bindings)
        self.assertIn('.pick_file()', bindings)
        self.assertIn('Background::Image(file.path().to_path_buf())', bindings)

    def test_load_and_callback_errors_are_visible_in_shared_controls(self):
        bindings = (ROOT / "src/ui/voice_background/bindings.rs").read_text()
        settings = (ROOT / "src/ui/slint/settings/pages/personal/background/tile-background-settings.slint").read_text()
        compact = "".join(bindings.split())
        self.assertIn("Preferences::load(&path)", compact)
        self.assertIn(".and_then(|preferences|apply(window,preferences.background,false))", compact)
        self.assertIn("set_background_error(error.to_string().into())", compact)
        self.assertIn('if VoiceState.background-error != ""', settings)
        for code in ["invalid-color", "invalid-image", "load-failed"]:
            self.assertIn('VoiceState.background-error == "' + code + '" ? @tr(', settings)
            self.assertIn('"' + code + '"', bindings)
        self.assertIn('"save-failed"', bindings)
        self.assertIn(': @tr("Your tile background could not be saved.', settings)


if __name__ == "__main__":
    unittest.main(verbosity=2)
