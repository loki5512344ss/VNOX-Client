#!/usr/bin/env python3
"""Source regression guardrails; run `uv run --no-project tests/feedback_layout.py`.

These guard the layout constraints behind task11. Pixel centering, clipping and
actual text elision still require enlarged native screenshots.
"""
from pathlib import Path
import re
import unittest

ROOT = Path(__file__).resolve().parents[1] / "src/ui/slint"


def source(relative):
    text = (ROOT / relative).read_text(encoding="utf-8")
    return re.sub(r"//[^\n]*", "", text)


def block_at(text, opening):
    depth = 1
    quoted = escaped = False
    for position in range(opening + 1, len(text)):
        char = text[position]
        if not quoted:
            depth += (char == "{") - (char == "}")
        if char == '"' and not escaped:
            quoted = not quoted
        escaped = char == "\\" and not escaped
        if depth == 0:
            return text[opening + 1:position]
    raise AssertionError("unbalanced source block")


def blocks(text, element):
    return [block_at(text, match.end() - 1)
            for match in re.finditer(r"\b" + element + r"\s*\{", text)]


def direct(body):
    """Remove child bodies so a child's width cannot satisfy its parent's rule."""
    result = []
    index = 0
    while index < len(body):
        if body[index] == "{":
            nested = block_at(body, index)
            index += len(nested) + 2
        else:
            result.append(body[index])
            index += 1
    return "".join(result)


class FeedbackLayout(unittest.TestCase):
    def test_member_actions_use_full_width_rows_and_flexible_elided_labels(self):
        text = source("chat/details/members-panel.slint")
        row = next(body for body in blocks(text, "Rectangle")
                   if "member.nickname" in body and "height: 52px" in direct(body))
        # ListView already sizes its delegates; pin the trailing column itself.
        columns = [body for body in blocks(row, "VerticalLayout")
                   if "HomeState.start-dm(account)" in body]
        self.assertTrue(any(re.search(r"\bwidth\s*:\s*[^;]+;", direct(body))
                            and re.search(r"horizontal-stretch\s*:\s*0\s*;", direct(body))
                            for body in columns),
                        "member actions need a fixed trailing column independent of labels")
        labels = next(body for body in blocks(row, "VerticalLayout") if "member.nickname" in body)
        self.assertRegex(direct(labels), r"horizontal-stretch\s*:\s*1\s*;")
        self.assertRegex(direct(labels), r"min-width\s*:\s*0px\s*;",
                         "long names must yield width to the action column")
        for body in blocks(labels, "Text"):
            self.assertRegex(body, r"overflow\s*:\s*elide\s*;")

    def test_friend_actions_do_not_depend_on_name_or_status_width(self):
        text = source("home/friends/friends-panel.slint")
        labels = next(body for body in blocks(text, "VerticalLayout")
                      if "friend.nickname" in body and not blocks(body, "VerticalLayout"))
        self.assertRegex(direct(labels), r"horizontal-stretch\s*:\s*1\s*;")
        self.assertRegex(direct(labels), r"min-width\s*:\s*0px\s*;")
        for body in blocks(labels, "Text"):
            self.assertRegex(body, r"overflow\s*:\s*elide\s*;")

    def test_dm_shield_uses_vertical_centering_wrapper(self):
        text = source("chat/chat-panel.slint")
        wrappers = [body for body in blocks(text, "VerticalLayout")
                    if 'icon: "shield-check"' in body]
        self.assertTrue(any(re.search(r"alignment\s*:\s*center\s*;", direct(body))
                            for body in wrappers),
                        "shield action needs a vertical layout centered within the header")

    def test_avatar_has_one_circular_border_geometry_for_both_states(self):
        text = source("common/avatar/avatar-view.slint")
        widths = re.findall(r"\bborder-width\s*:", text)
        self.assertEqual(len(widths), 1,
                         "normal and speaking borders must share one geometry")
        self.assertRegex(text, r"border-color\s*:[^;]*root\.speaking[^;]*Theme\.success",
                         "the single ring changes color when speaking")
        self.assertRegex(text, r"border-radius\s*:\s*(self|root)\.width\s*/\s*2\s*;")
        self.assertNotRegex(text, r"if\s+root\.speaking\s*:\s*Rectangle",
                            "a second speaking overlay recreates the mismatched rings")


if __name__ == "__main__":
    unittest.main(verbosity=2)
