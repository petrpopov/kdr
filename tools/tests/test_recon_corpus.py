"""Tests for tools/recon_corpus.py -- corpus reading, no IDA, no network."""
import json
import os
import sys
import tempfile
import unittest

sys.path.insert(0, os.path.join(os.path.dirname(__file__), ".."))

import recon_corpus


def make_corpus(root):
    """Build a miniature but structurally REAL corpus: same file names, same
    column order as tools/recon_index.py writes."""
    os.makedirs(os.path.join(root, "code"))
    os.makedirs(os.path.join(root, "code_failed"))
    with open(os.path.join(root, "meta.json"), "w") as fh:
        json.dump({"sha256": "abc123", "image_base": "0x400000",
                   "counts": {"functions": 2}}, fh)
    with open(os.path.join(root, "functions.tsv"), "w") as fh:
        fh.write("0x4ACDA0\t96\t.text\tdecompiled\tsub_4ACDA0\tsub_4ACDA0\n")
        fh.write("0x418890\t32\t.text\tfailed\tsub_418890\tsub_418890\n")
    with open(os.path.join(root, "callgraph.tsv"), "w") as fh:
        fh.write("0x418890\tsub_418890\t0x4ACDA0\tsub_4ACDA0\n")
    with open(os.path.join(root, "strings.tsv"), "w") as fh:
        fh.write("0x600000\t11\tsystem.cfg\t0x4ACDA0:sub_4ACDA0\n")
    return root


class TestLoadCorpus(unittest.TestCase):
    def test_reads_meta_and_functions(self):
        with tempfile.TemporaryDirectory() as d:
            make_corpus(d)
            c = recon_corpus.Corpus(d)
            self.assertEqual(c.sha256, "abc123")
            self.assertEqual(len(c.functions), 2)
            fn = c.functions["0x4ACDA0"]
            self.assertEqual(fn.name, "sub_4ACDA0")
            self.assertEqual(fn.status, "decompiled")
            self.assertEqual(fn.size, 96)

    def test_callers_and_callees_are_indexed_both_ways(self):
        with tempfile.TemporaryDirectory() as d:
            make_corpus(d)
            c = recon_corpus.Corpus(d)
            self.assertEqual(c.callers_of("0x4ACDA0"), [("0x418890", "sub_418890")])
            self.assertEqual(c.callees_of("0x418890"), [("0x4ACDA0", "sub_4ACDA0")])
            self.assertEqual(c.callers_of("0x418890"), [])

    def test_strings_are_attached_to_referencing_function(self):
        with tempfile.TemporaryDirectory() as d:
            make_corpus(d)
            c = recon_corpus.Corpus(d)
            self.assertEqual(c.strings_of("0x4ACDA0"), ["system.cfg"])
            self.assertEqual(c.strings_of("0x418890"), [])

    def test_missing_corpus_raises_a_clear_error(self):
        with tempfile.TemporaryDirectory() as d:
            with self.assertRaises(FileNotFoundError) as ctx:
                recon_corpus.Corpus(os.path.join(d, "nope"))
            self.assertIn("recon_index.py", str(ctx.exception))


if __name__ == "__main__":
    unittest.main()
