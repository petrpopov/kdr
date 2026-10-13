#!/usr/bin/env python3
"""Read-only access to a corpus built by tools/recon_index.py.

Plain stdlib python3 -- no idalib, no IDA, no third-party packages. This is the
shared base for recon_normalize.py / recon_note.py / recon_vtables.py so the
corpus file format is described in exactly ONE place.
"""
import json
import os
import sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from kdr_env import recon_root  # noqa: E402  (KDR_RECON_DIR: окружение или ../.cargo/config.toml)
from collections import namedtuple

# Корень корпуса: `KDR_RECON_DIR` (tools/kdr_env.py), умолчания-пути машины нет.

Func = namedtuple("Func", "ea size segment status name demangled")


def cache_dir_for(stem, cache_root=None):
    return os.path.join(os.path.expanduser(cache_root or recon_root()), stem)


def _read_tsv(path):
    if not os.path.isfile(path):
        return []
    rows = []
    with open(path, encoding="utf-8") as fh:
        for line in fh:
            line = line.rstrip("\n")
            if line:
                rows.append(line.split("\t"))
    return rows


class Corpus:
    """A corpus directory: <cache-root>/<stem>/."""

    def __init__(self, path):
        self.path = os.path.abspath(os.path.expanduser(path))
        meta_path = os.path.join(self.path, "meta.json")
        if not os.path.isfile(meta_path):
            raise FileNotFoundError(
                f"no corpus at {self.path} -- run tools/recon_index.py first"
            )
        with open(meta_path) as fh:
            self.meta = json.load(fh)

        self.functions = {}
        for row in _read_tsv(os.path.join(self.path, "functions.tsv")):
            if len(row) < 6:
                continue
            ea, size, seg, status, name, demangled = row[:6]
            self.functions[ea] = Func(ea, int(size), seg, status, name, demangled)

        self._callers = {}
        self._callees = {}
        for row in _read_tsv(os.path.join(self.path, "callgraph.tsv")):
            if len(row) < 4:
                continue
            caller_ea, caller_name, callee_ea, callee_name = row[:4]
            self._callees.setdefault(caller_ea, []).append((callee_ea, callee_name))
            self._callers.setdefault(callee_ea, []).append((caller_ea, caller_name))

        self._strings = {}
        for row in _read_tsv(os.path.join(self.path, "strings.tsv")):
            if len(row) < 4:
                continue
            text, refs = row[2], row[3]
            for ref in refs.split(","):
                if ref:
                    self._strings.setdefault(ref.split(":")[0], []).append(text)

    @property
    def sha256(self):
        return self.meta.get("sha256", "")

    def callers_of(self, ea):
        return self._callers.get(ea, [])

    def callees_of(self, ea):
        return self._callees.get(ea, [])

    def strings_of(self, ea):
        return self._strings.get(ea, [])

    def body_path(self, ea):
        """Absolute path of the pseudocode (or failed-disassembly) file, or None."""
        tag = f"{int(ea, 16):08X}"
        for sub in ("code", "code_failed"):
            d = os.path.join(self.path, sub)
            if not os.path.isdir(d):
                continue
            for fn in os.listdir(d):
                if fn.startswith(tag + "_"):
                    return os.path.join(d, fn)
        return None
