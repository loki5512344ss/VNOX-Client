"""Source contracts for task 14; run with uv run --no-project this file."""
import json
import pathlib
import re
import unittest

ROOT = pathlib.Path(__file__).resolve().parents[1]


def source(path):
    return (ROOT / path).read_text()


class ContentContract(unittest.TestCase):
    def test_russian_ui_uses_formal_address(self):
        catalog = json.loads(source("translations/ru.json"))
        informal = r"\b(?:ты|тебе|тебя|твой|твоё|твоей|твоём|твоего|твою|введи|выбери|нажми|добавь|укажи|сохрани|скопируй|перетащи|определи|спроси|подключись|отправь|отмени|вставь|поделись|обрежь|открой|проверь|измени|примени|попробуй|выбирай|хочешь|сравни|доверяй|удерживай|отпусти|повтори|сделай|пригласи|перетаскивай)\b"
        found = [key for key, value in catalog.items() if isinstance(value, str) and re.search(informal, value, re.I)]
        self.assertEqual(found, [], "Informal Russian UI entries")

    def test_forum_preview_localizes_today(self):
        fixtures = source("examples/ui_preview/fixtures.rs")
        self.assertNotIn('updated: "Today', fixtures)
        self.assertIn('updated: "12:40"', fixtures)

    def test_dm_presence_uses_account_state_and_unknown_is_offline(self):
        model = source("src/ui/nav/model.rs")
        self.assertRegex(model, r"presence:[\s\S]*?presences[\s\S]*?get\(&c.other_account_id\)[\s\S]*?offline")
        structs = source("src/ui/slint/common/types/structs.slint")
        self.assertRegex(structs, r"struct DmItem \{[^}]*presence: string")
        row = source("src/ui/slint/nav/sidebar/channel-row.slint")
        self.assertIn("presence: root.presence", row)
        self.assertIn("PresenceDot", row)

    def test_unread_badge_is_round_and_bounds_large_counts(self):
        row = source("src/ui/slint/nav/sidebar/channel-row.slint")
        self.assertIn('root.unread > 99 ? "99+"', row)
        self.assertIn("border-radius: 9px", row)
        self.assertIn("height: 18px", row)
        self.assertIn("badge.preferred-width + 10px", row)

    def test_links_are_not_rendered_twice_and_original_copy_is_preserved(self):
        row = source("src/ui/slint/chat/messages/message-row.slint")
        self.assertNotIn("Text { text: link;", row)
        self.assertIn("ChatState.open-message-link(link)", row)
        self.assertIn("tooltip: link", row)
        self.assertIn('text: @tr("Open link")', row)
        self.assertIn('original: root.message.media_source != "" ? root.message.media_source : root.message.content', row)

    def test_server_fallback_and_switch_have_meaningful_labels(self):
        rail = source("src/ui/slint/nav/rail/server-rail.slint")
        self.assertIn('SessionState.node-name != ""', rail)
        self.assertIn('name: guild.name', rail)
        badge = source("src/ui/slint/nav/rail/node-badge.slint")
        self.assertIn('tooltip: root.name', badge)
        self.assertIn('text: @tr("Nodes")', rail)
        self.assertIn('tooltip: @tr("Switch node")', rail)


if __name__ == "__main__":
    unittest.main()
