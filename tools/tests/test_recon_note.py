"""Tests for tools/recon_note.py -- the durable annotation layer."""
import os
import sys
import tempfile
import unittest

sys.path.insert(0, os.path.join(os.path.dirname(__file__), ".."))

import recon_note


class TestAnnotations(unittest.TestCase):
    def test_add_then_load_roundtrips(self):
        with tempfile.TemporaryDirectory() as d:
            p = os.path.join(d, "kdgame.jsonl")
            recon_note.add(p, ea="0x4ACDA0", sha256="abc123",
                           title="gamma ramp", body="ramp[i] = pow(i/255, 1/gamma) * 65535",
                           tags=["gamma", "video"], status="understood", by="test")
            notes = recon_note.load(p)
            self.assertEqual(len(notes["0x4ACDA0"]), 1)
            n = notes["0x4ACDA0"][0]
            self.assertEqual(n["title"], "gamma ramp")
            self.assertEqual(n["tags"], ["gamma", "video"])
            self.assertEqual(n["status"], "understood")

    def test_append_only_keeps_history_newest_last(self):
        with tempfile.TemporaryDirectory() as d:
            p = os.path.join(d, "kdgame.jsonl")
            recon_note.add(p, ea="0x4ACDA0", sha256="abc", title="first",
                           body="b1", tags=[], status="partial", by="a")
            recon_note.add(p, ea="0x4ACDA0", sha256="abc", title="second",
                           body="b2", tags=[], status="understood", by="b")
            notes = recon_note.load(p)
            self.assertEqual([n["title"] for n in notes["0x4ACDA0"]], ["first", "second"])

    def test_notes_for_a_different_binary_are_not_returned(self):
        with tempfile.TemporaryDirectory() as d:
            p = os.path.join(d, "kdgame.jsonl")
            recon_note.add(p, ea="0x4ACDA0", sha256="OLD", title="stale",
                           body="", tags=[], status="understood", by="a")
            recon_note.add(p, ea="0x4ACDA0", sha256="NEW", title="fresh",
                           body="", tags=[], status="understood", by="a")
            notes = recon_note.load(p, sha256="NEW")
            self.assertEqual([n["title"] for n in notes["0x4ACDA0"]], ["fresh"])

    def test_load_of_a_missing_file_is_empty_not_an_error(self):
        with tempfile.TemporaryDirectory() as d:
            self.assertEqual(recon_note.load(os.path.join(d, "none.jsonl")), {})

    def test_rejects_an_unknown_status(self):
        with tempfile.TemporaryDirectory() as d:
            p = os.path.join(d, "kdgame.jsonl")
            with self.assertRaises(ValueError):
                recon_note.add(p, ea="0x1", sha256="a", title="t", body="",
                               tags=[], status="probably-fine", by="a")


if __name__ == "__main__":
    unittest.main()
