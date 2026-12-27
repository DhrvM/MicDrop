import json
import tempfile
import unittest
from collections import Counter
from pathlib import Path

from fixtures import HERE, corpus, digest
from report import render
from run import replay, summarize_commands
from score import score


class EvaluationTests(unittest.TestCase):
    def test_safety_cases_are_separate(self):
        checks = json.loads((HERE / "safety.json").read_text())
        original = json.loads((HERE / "commands.json").read_text())
        ids = {row["id"] for row in checks}
        self.assertEqual(len(ids), len(checks))
        self.assertTrue(ids.isdisjoint(row["id"] for row in original))
        self.assertTrue(all(row["spoken"] is False for row in checks))
        self.assertEqual({row["raw"] == row["expected"] for row in checks}, {True, False})

    def test_replay_rejects_different_audio(self):
        with tempfile.TemporaryDirectory() as tmp:
            source = Path(tmp)
            folder = source / "out"
            folder.mkdir()
            (source / "audio").mkdir()
            (source / "audio/test.wav").write_bytes(b"changed")
            old = {"backend": "whisper", "commands": [],
                   "corpus_sha256": digest(HERE / "cases.json"),
                   "commands_sha256": digest(HERE / "commands.json"),
                   "per_case": [{"id": "test", "wav_sha256": "original"}]}
            (source / "whisper.json").write_text(json.dumps(old))
            with self.assertRaisesRegex(ValueError, "Recording mismatch"):
                replay("whisper", source, folder, [{"id": "test"}], [])

    def test_reader_set(self):
        cases = corpus()
        self.assertEqual(Counter(c["length"] for c in cases), Counter(short=10, medium=10, long=10))
        self.assertEqual(len({c["sha256"] for c in cases}), 30)
        self.assertEqual(len({c["source_id"] for c in cases}), 30)
        self.assertEqual(sum(len(c["terms"]) for c in cases), 73)

    def test_empty_recognition_is_not_a_successful_erase(self):
        result = {"commands": [{"expected": "", "passed": True,
                                "spoken": {"hypothesis": "", "actual": ""}}]}
        summarize_commands(result)
        self.assertEqual(result["command_summary"]["exact_spoken"], 0)

    def test_html_has_audio_and_escaped_outputs(self):
        cases = corpus()
        result = score(cases, {c["id"]: "<bad> & text" for c in cases})
        result["commands"] = [
            {"id": "scratch", "actual": "Keep. ", "expected": "Keep.", "passed": False,
             "spoken": {"actual": "Keep.", "hypothesis": "Keep. Delete. Scratch that."}}
        ]
        summarize_commands(result)
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "index.html"
            render(result, path)
            html = path.read_text()
        self.assertEqual(html.count("<audio "), 31)
        self.assertIn("Keep.␠", html)
        self.assertIn("1/1 exact spoken results", html)
        self.assertIn("&lt;bad&gt;", html)
        self.assertNotIn("<bad>", html)

    def test_commands_include_corrections_and_literals(self):
        commands = json.loads((HERE / "commands.json").read_text())
        self.assertEqual(len({c["id"] for c in commands}), len(commands))
        self.assertTrue(any("scratch that" in c["raw"].lower() and c["raw"] == c["expected"]
                            for c in commands))
        self.assertTrue(any(c["category"] == "scratch" and c["expected"] == ""
                            and c["spoken"] for c in commands))
