# Recon-корпус как граф знаний — план реализации

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Проиндексировать декомпилированный `kdgame.exe` в `codebase-memory-mcp` как граф, доступный запросами, добавить снаружи vtable-слоты из RTTI и завести накопительный слой аннотаций в git.

**Architecture:** Нормализатор превращает Hex-Rays-псевдокод в валидный C и впечатывает в каждую функцию шапку-комментарий (метаданные + аннотации), которая становится индексируемым `docstring`. Отдельный idalib-скрипт обходит MSVC RTTI и генерирует C-файлы-vtable, по которым сервер сам строит рёбра «класс → слот → метод». Аннотации живут в git как JSONL и втягиваются в индекс на каждой сборке.

**Tech Stack:** системный `python3` (stdlib only, `unittest`); `.venv-ida/bin/python` + idalib только для RTTI-обхода; `codebase-memory-mcp` через MCP-инструменты.

**Спека:** `docs/superpowers/specs/2026-07-30-recon-graph-index-design.md`

---

## Предпосылки (проверены, не предполагаются)

* Корпус существует: `~/.cache/kdr-recon/kdgame/`, 10039 файлов в `code/`, 3 в `code_failed/`, `meta.json` со `sha256 = d712d652cf2291668accef61106b262e27361f0a6ac6a0db87d77d848dcb15d0`, image base `0x400000`.
* `rtti.tsv` — **990 строк, все `kind == vftable`** (текущий regex вообще не извлекает `type_descriptor`). Среди них `GameScreen 0x6857A4`, `GameScreenController 0x69373C`, `PoLGameLevel 0x68306C`.
* `pytest` **не установлен**. Тесты пишутся на `unittest` из stdlib.
* Артефакты Hex-Rays в корпусе (число файлов): `@<reg>` 115, `__usercall/__userpurge` 115, `__noreturn` 27, `__PAIR` 14, `__hidden` 11, `MEMORY[` 9, `_UNKNOWN` 4, `__asm` 3. `__spoils`, `__pure`, `__return_ptr`, `__high` — отсутствуют.
* Baseline: сырой псевдокод даёт 217/300 нод `Function` на срезе; после снятия `@<...>` и конвенций — 300/300.

## Структура файлов

| файл | ответственность |
|---|---|
| `tools/recon_corpus.py` | **создать.** Чтение корпуса: `meta.json`, TSV-таблицы, JSONL-аннотации. Чистые функции, без CLI, без IDA. Общая база для трёх инструментов ниже. |
| `tools/recon_normalize.py` | **создать.** Нормализация текста псевдокода в валидный C + сборка дерева `index_src/`. CLI. |
| `tools/recon_note.py` | **создать.** CLI аннотаций: `add` / `list`. |
| `tools/recon_vtables.py` | **создать.** idalib: обход RTTI → `vtables.tsv` → генерация C-файлов vtable. |
| `tools/tests/__init__.py` | **создать, пустой.** Без него `unittest discover -t .` падает с `Start directory is not importable`. |
| `tools/tests/test_recon_corpus.py` | **создать.** Тесты чтения корпуса и аннотаций. |
| `tools/tests/test_recon_normalize.py` | **создать.** Тесты нормализации и шапки. |
| `tools/tests/test_recon_note.py` | **создать.** Тесты записи/чтения аннотаций. |
| `recon/annotations/kdgame.jsonl` | **создать.** Аннотации в git. |
| `docs/04-recon-corpus.md` | **изменить.** Новая точка входа агента. |
| `CLAUDE.md` | **изменить.** Раздел про recon-корпус. |
| `HANDOFF.md` | **изменить.** Итог и статус. |

Разделение по ответственности, а не по слоям: `recon_corpus.py` знает формат корпуса и больше ничего; `recon_normalize.py` знает синтаксис Hex-Rays; `recon_vtables.py` — единственный, кому нужна IDA.

Все тесты гоняются одной командой:

```bash
python3 -m unittest discover -s tools/tests -t . -v
```

---

## Task 1: Скелет тестов и чтение метаданных корпуса

**Files:**
- Create: `tools/recon_corpus.py`
- Test: `tools/tests/test_recon_corpus.py`

- [ ] **Step 1: Написать падающий тест**

Создать `tools/tests/test_recon_corpus.py`:

```python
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
```

- [ ] **Step 2: Запустить, убедиться, что падает**

```bash
python3 -m unittest discover -s tools/tests -t . -v
```

Ожидается: `ModuleNotFoundError: No module named 'recon_corpus'`.

- [ ] **Step 3: Реализовать минимум**

Создать `tools/recon_corpus.py`:

```python
#!/usr/bin/env python3
"""Read-only access to a corpus built by tools/recon_index.py.

Plain stdlib python3 -- no idalib, no IDA, no third-party packages. This is the
shared base for recon_normalize.py / recon_note.py / recon_vtables.py so the
corpus file format is described in exactly ONE place.
"""
import json
import os
from collections import namedtuple

DEFAULT_CACHE_ROOT = os.environ.get(
    "KDR_RECON_CACHE", os.path.expanduser("~/.cache/kdr-recon")
)

Func = namedtuple("Func", "ea size segment status name demangled")


def cache_dir_for(stem, cache_root=None):
    return os.path.join(os.path.expanduser(cache_root or DEFAULT_CACHE_ROOT), stem)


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
```

- [ ] **Step 4: Запустить тесты**

```bash
python3 -m unittest discover -s tools/tests -t . -v
```

Ожидается: `Ran 4 tests` / `OK`.

- [ ] **Step 5: Проверить на настоящем корпусе**

```bash
python3 -c "
import sys; sys.path.insert(0,'tools')
import recon_corpus
c = recon_corpus.Corpus(recon_corpus.cache_dir_for('kdgame'))
print('functions:', len(c.functions))
print('callers of sub_4ACDA0:', c.callers_of('0x4ACDA0'))
print('body:', c.body_path('0x4ACDA0'))
"
```

Ожидается: `functions: 10041`, непустой путь к телу, список вызывающих (может быть пуст — это законно).

- [ ] **Step 6: Коммит**

```bash
git add tools/recon_corpus.py tools/tests/test_recon_corpus.py
git commit -m "tools: corpus reader shared by the recon graph-index tools"
```

---

## Task 2: Нормализация псевдокода в валидный C

**Files:**
- Create: `tools/recon_normalize.py`
- Test: `tools/tests/test_recon_normalize.py`

- [ ] **Step 1: Написать падающий тест**

Создать `tools/tests/test_recon_normalize.py`:

```python
"""Tests for tools/recon_normalize.py -- Hex-Rays pseudocode -> valid C."""
import os
import sys
import unittest

sys.path.insert(0, os.path.join(os.path.dirname(__file__), ".."))

import recon_normalize as rn


class TestToValidC(unittest.TestCase):
    def test_strips_register_annotations_and_usercall(self):
        # This is the REAL signature of sub_4ACDA0, the gamma ramp -- the
        # function the raw corpus loses. Verbatim from the corpus.
        src = "int __usercall sub_4ACDA0@<eax>(int a1@<edi>, int a2@<esi>, float a3)"
        out = rn.to_valid_c(src)
        self.assertNotIn("@<", out)
        self.assertNotIn("__usercall", out)
        self.assertIn("sub_4ACDA0", out)
        self.assertIn("float a3", out)

    def test_strips_every_calling_convention(self):
        for conv in ("__thiscall", "__stdcall", "__fastcall", "__cdecl",
                     "__userpurge", "__noreturn", "__hidden"):
            out = rn.to_valid_c(f"int {conv} f(int a)")
            self.assertNotIn(conv, out, f"{conv} survived")
            self.assertIn("f(int a)", out)

    def test_does_not_touch_identifiers_that_merely_contain_a_convention(self):
        src = "int my__cdecl_helper(int a);"
        self.assertEqual(rn.to_valid_c(src), src)

    def test_leaves_ordinary_pseudocode_alone(self):
        src = "  v3 = *(_DWORD *)(a1 + 0xCC);\n  return __PAIR__(v3, 0);\n"
        self.assertEqual(rn.to_valid_c(src), src)

    def test_inline_asm_body_is_commented_out(self):
        # 3 functions in the corpus carry __asm, which is not valid C and
        # would drop them from the graph entirely.
        src = "int f()\n{\n  __asm { int 3 }\n  return 0;\n}\n"
        out = rn.to_valid_c(src)
        self.assertNotIn("__asm {", out)
        self.assertIn("/* __asm", out)
        self.assertIn("return 0;", out)


class TestPointerSpacing(unittest.TestCase):
    def test_pointer_return_type_stays_parseable(self):
        src = "_DWORD *__thiscall sub_4A0270(_DWORD *this, int a2)"
        out = rn.to_valid_c(src)
        self.assertNotIn("__thiscall", out)
        self.assertIn("_DWORD *", out)
        self.assertIn("sub_4A0270(", out)


if __name__ == "__main__":
    unittest.main()
```

- [ ] **Step 2: Запустить, убедиться, что падает**

```bash
python3 -m unittest tools.tests.test_recon_normalize -v
```

Ожидается: `ModuleNotFoundError: No module named 'recon_normalize'`.

- [ ] **Step 3: Реализовать минимум**

Создать `tools/recon_normalize.py` (пока только функция; CLI добавит Task 5):

```python
#!/usr/bin/env python3
"""Turn a recon corpus into a tree that codebase-memory-mcp can index.

WHY THIS EXISTS: Hex-Rays output is NOT valid C. A measurement on a 300-function
slice of the kdgame corpus: the raw pseudocode yields 217/300 Function nodes --
28% silently vanish, among them sub_4ACDA0, the gamma ramp, whose signature is

    int __usercall sub_4ACDA0@<eax>(int a1@<edi>, int a2@<esi>, float a3)

Stripping the register annotations and the calling conventions brings that to
300/300. The losses are worst exactly where the code is hardest (SSE/float), so
leaving them out would blind the index in the places it is most needed.
"""
import re

# Calling conventions and Hex-Rays type modifiers. \b on both sides so that an
# identifier merely CONTAINING one (my__cdecl_helper) is left alone.
_CONVENTIONS = re.compile(
    r"\b__(?:usercall|userpurge|thiscall|stdcall|fastcall|cdecl|noreturn|hidden)\b"
)
# Register bindings: @<eax>, @<edi>, @<xmm0>...
_REG_BINDING = re.compile(r"@<[^>]*>")
# Inline asm blocks -- 3 functions in the corpus. Not valid C at all.
# Capture the BODY, so the braces can be dropped rather than kept inside the
# comment: a stray `{` in a comment still breaks brace matching, and the plan's
# own test asserts the literal `__asm {` is gone.
_ASM_BLOCK = re.compile(r"__asm\s*\{([^}]*)\}", re.DOTALL)


def to_valid_c(text):
    """Rewrite Hex-Rays pseudocode into something a C parser accepts.

    Deliberately textual, not a parser: the goal is only to get tree-sitter to
    recognise the function definition. Semantics are untouched -- the body is
    still the same pseudocode, and recon_query.py still serves the ORIGINAL
    text when a human needs to read it.
    """
    text = _ASM_BLOCK.sub(
        lambda m: "/* __asm\n" + m.group(1).replace("*/", "* /") + "\n*/", text)
    text = _REG_BINDING.sub("", text)
    text = _CONVENTIONS.sub("", text)
    return text
```

- [ ] **Step 4: Запустить тесты**

```bash
python3 -m unittest discover -s tools/tests -t . -v
```

Ожидается: `Ran 10 tests` / `OK`.

- [ ] **Step 5: Коммит**

```bash
git add tools/recon_normalize.py tools/tests/test_recon_normalize.py
git commit -m "tools: normalize Hex-Rays pseudocode into parseable C"
```

---

## Task 3: Аннотации — формат и CLI

**Files:**
- Create: `tools/recon_note.py`
- Create: `recon/annotations/kdgame.jsonl`
- Test: `tools/tests/test_recon_note.py`

- [ ] **Step 1: Написать падающий тест**

Создать `tools/tests/test_recon_note.py`:

```python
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
```

- [ ] **Step 2: Запустить, убедиться, что падает**

```bash
python3 -m unittest tools.tests.test_recon_note -v
```

Ожидается: `ModuleNotFoundError: No module named 'recon_note'`.

- [ ] **Step 3: Реализовать минимум**

Создать `tools/recon_note.py`:

```python
#!/usr/bin/env python3
"""The durable recon annotation layer: what agents have already worked out.

Append-only JSONL, keyed by (binary sha256, function address), living in GIT --
not in the cache. The cache is derived and gets rebuilt; these notes are the
expensive part and must survive --rebuild, a wiped ~/.cache, and a branch switch.
They are also what a human reviews in a diff.

recon_normalize.py stamps them into the pseudocode header, which makes them the
function's `docstring` in the graph -- so "which functions do we already
understand about lighting" is an ordinary search, not a grep through prose.

Usage:
  python3 tools/recon_note.py add --target kdgame --ea 0x4ACDA0 \
      --title "gamma ramp" --body "ramp[i]=pow(i/255,1/gamma)*65535" \
      --tags gamma,video --status understood
  python3 tools/recon_note.py list --target kdgame --tag gamma
  python3 tools/recon_note.py list --target kdgame --status unresolved
"""
import argparse
import json
import os
import sys
import time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import recon_corpus

STATUSES = ("understood", "partial", "unresolved")

REPO_ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))


def annotations_path(stem):
    return os.path.join(REPO_ROOT, "recon", "annotations", f"{stem}.jsonl")


def normalize_ea(ea):
    return f"0x{int(ea, 16):X}"


def add(path, ea, sha256, title, body, tags, status, by, when=None):
    if status not in STATUSES:
        raise ValueError(f"status must be one of {STATUSES}, got {status!r}")
    rec = {
        "sha256": sha256,
        "ea": normalize_ea(ea),
        "title": title,
        "body": body,
        "tags": list(tags),
        "status": status,
        "by": by,
        "date": when or time.strftime("%Y-%m-%d"),
    }
    os.makedirs(os.path.dirname(os.path.abspath(path)), exist_ok=True)
    with open(path, "a", encoding="utf-8") as fh:
        fh.write(json.dumps(rec, ensure_ascii=False, sort_keys=True) + "\n")
    return rec


def load(path, sha256=None):
    """-> {ea: [record, ...]} in file order (oldest first). Records whose
    sha256 does not match are skipped when sha256 is given: a note written
    against a DIFFERENT build of the binary may point at a different function."""
    out = {}
    if not os.path.isfile(path):
        return out
    with open(path, encoding="utf-8") as fh:
        for line in fh:
            line = line.strip()
            if not line:
                continue
            rec = json.loads(line)
            if sha256 and rec.get("sha256") != sha256:
                continue
            out.setdefault(rec["ea"], []).append(rec)
    return out


def cmd_add(args):
    corpus = recon_corpus.Corpus(recon_corpus.cache_dir_for(args.target))
    ea = normalize_ea(args.ea)
    if ea not in corpus.functions:
        print(f"warning: {ea} is not a known function in the {args.target} corpus")
    rec = add(
        annotations_path(args.target), ea=ea, sha256=corpus.sha256,
        title=args.title, body=args.body,
        tags=[t for t in args.tags.split(",") if t],
        status=args.status, by=args.by,
    )
    print(f"{annotations_path(args.target)}: + {rec['ea']} [{rec['status']}] {rec['title']}")


def cmd_list(args):
    corpus = recon_corpus.Corpus(recon_corpus.cache_dir_for(args.target))
    notes = load(annotations_path(args.target), sha256=corpus.sha256)
    n = 0
    for ea in sorted(notes, key=lambda x: int(x, 16)):
        for rec in notes[ea]:
            if args.tag and args.tag not in rec["tags"]:
                continue
            if args.status and rec["status"] != args.status:
                continue
            fn = corpus.functions.get(ea)
            name = fn.name if fn else "?"
            print(f"{ea}  {name:24} [{rec['status']:10}] {rec['title']}")
            if rec["body"]:
                print(f"    {rec['body']}")
            n += 1
    print(f"-- {n} note(s) --", file=sys.stderr)


def main():
    ap = argparse.ArgumentParser(description=__doc__,
                                 formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = ap.add_subparsers(dest="cmd", required=True)

    p = sub.add_parser("add")
    p.add_argument("--target", default="kdgame")
    p.add_argument("--ea", required=True)
    p.add_argument("--title", required=True)
    p.add_argument("--body", default="")
    p.add_argument("--tags", default="")
    p.add_argument("--status", default="partial", choices=STATUSES)
    p.add_argument("--by", default="claude")
    p.set_defaults(fn=cmd_add)

    p = sub.add_parser("list")
    p.add_argument("--target", default="kdgame")
    p.add_argument("--tag")
    p.add_argument("--status", choices=STATUSES)
    p.set_defaults(fn=cmd_list)

    args = ap.parse_args()
    args.fn(args)


if __name__ == "__main__":
    main()
```

- [ ] **Step 4: Запустить тесты**

```bash
python3 -m unittest discover -s tools/tests -t . -v
```

Ожидается: `Ran 15 tests` / `OK`.

- [ ] **Step 5: Завести файл аннотаций с первой настоящей записью**

Первая запись — не выдуманная: это уже доказанный факт из `crates/kdgame/recon/LIGHTING-AND-GAMMA.md`.

```bash
python3 tools/recon_note.py add --target kdgame --ea 0x4ACDA0 \
  --title "gamma ramp builder" \
  --body "ramp[i] = pow(i/255, 1/gamma) * 65535; exponent is 1/gamma so the stock default 0.8 DARKENS. Constants read from .rdata: 1.0, 1/255, 65535, clamps 0.5/6.0. Verified against raw disassembly because the first recon summary had the direction backwards." \
  --tags gamma,video,verified --status understood --by handoff
```

Ожидается строка `.../recon/annotations/kdgame.jsonl: + 0x4ACDA0 [understood] gamma ramp builder`.

- [ ] **Step 6: Проверить чтение**

```bash
python3 tools/recon_note.py list --target kdgame --tag gamma
```

Ожидается одна строка с `sub_4ACDA0` и статусом `understood`.

- [ ] **Step 7: Коммит**

```bash
git add tools/recon_note.py tools/tests/test_recon_note.py recon/annotations/kdgame.jsonl
git commit -m "tools: durable recon annotation layer in git (JSONL, keyed by sha256+ea)"
```

---

## Task 4: Шапка-комментарий, которая становится docstring

**Files:**
- Modify: `tools/recon_normalize.py`
- Modify: `tools/tests/test_recon_normalize.py`

Установлено измерением: комментарий непосредственно перед функцией попадает в граф как
`Function.docstring` и индексируется BM25. Значит шапка — это не украшение, а способ сделать
метаданные и знания искомыми.

**ИЗМЕРЕНО (уточнение, ценой одного провала — см. журнал):** форма комментария решает всё.

| форма перед определением | что попадает в `docstring` |
|---|---|
| блочный `/* … */` | **целиком**, все строки, включая вложенный текст |
| несколько строк `// …` | **только ПОСЛЕДНЯЯ строка** |
| блок, а за ним строка `// …` | **побеждает `//`-строка**, блок теряется |

Отсюда три жёстких требования, иначе шапки в графе не будет:
1. шапка — **ОДИН блочный комментарий**, а не набор `//`;
2. между шапкой и объявлением **не должно остаться ни одной `//`-строки**; тела корпуса
   открываются баннером `// <name> @ <ea>`, а 239 из них — ещё и ремаркой Hex-Rays
   (`// attributes: thunk`). Баннер снимается, ремарка вносится ВНУТРЬ блока;
3. `*/` из свободного текста аннотации экранируется как `* /` — иначе комментарий
   закроется раньше времени (ровно как уже сделано в `render_failed_function`).

**И порядок строк тоже измерен:** `docstring` **обрезается на ~500 символах**. При
`UNANNOTATED`/`KNOWN` в конце шапки маркер не доживал до графа у 443 функций из 10041
(у тех, у кого много callers/callees/strings). Поэтому знание идёт ПЕРВЫМ, сразу за строкой
идентичности, а граф вызовов — после: «какие функции уже разобраны» и есть тот вопрос, ради
которого строится индекс, а callers/callees доступны ещё и через рёбра `CALLS`.

- [ ] **Step 1: Написать падающий тест**

Дописать в `tools/tests/test_recon_normalize.py`:

```python
class TestHeader(unittest.TestCase):
    def _header(self, **kw):
        base = dict(
            ea="0x4ACDA0", name="sub_4ACDA0", size=96, status="decompiled",
            demangled="sub_4ACDA0", callers=[("0x418890", "sub_418890")],
            callees=[], strings=["system.cfg"], notes=[],
        )
        base.update(kw)
        return rn.build_header(**base)

    def test_header_is_one_block_comment(self):
        h = self._header()
        self.assertTrue(h.startswith("/*"), f"does not open a block: {h[:20]!r}")
        self.assertTrue(h.rstrip().endswith("*/"), f"does not close: {h[-20:]!r}")
        self.assertNotIn("//", h)

    def test_header_body_never_closes_the_comment_early(self):
        h = self._header(notes=[{
            "title": "uses /* and */ markers",
            "body": "the loop ends at */ in the original listing",
            "tags": [], "status": "partial", "by": "a", "date": "2026-07-30",
        }])
        self.assertEqual(h.count("*/"), 1, "the comment closes more than once")
        self.assertTrue(h.rstrip().endswith("*/"))
        self.assertIn("* /", h)                      # escaped, not deleted
        self.assertIn("in the original listing", h)  # and nothing was lost

    def test_knowledge_comes_before_the_call_graph(self):
        # The docstring is truncated at ~500 chars; with the marker last, 443 of
        # 10041 functions lost it.
        h = self._header(callees=[(f"0x{i:06X}", f"sub_{i:06X}") for i in range(24)],
                         strings=[f"string number {i}" for i in range(12)])
        self.assertLess(h.index("UNANNOTATED"), h.index("callers:"))

    def test_header_carries_address_size_and_status(self):
        h = self._header()
        self.assertIn("0x4ACDA0", h)
        self.assertIn("size=96", h)
        self.assertIn("decompiled", h)

    def test_header_lists_callers_callees_and_strings(self):
        h = self._header()
        self.assertIn("sub_418890", h)
        self.assertIn("system.cfg", h)

    def test_header_embeds_annotations_so_they_become_the_docstring(self):
        h = self._header(notes=[{
            "title": "gamma ramp builder", "body": "exponent is 1/gamma",
            "tags": ["gamma", "video"], "status": "understood",
            "by": "handoff", "date": "2026-07-30",
        }])
        self.assertIn("KNOWN: gamma ramp builder", h)
        self.assertIn("exponent is 1/gamma", h)
        self.assertIn("gamma", h)
        self.assertIn("understood", h)

    def test_unannotated_function_says_so_explicitly(self):
        # An agent must be able to ask "what is still unexplored" -- silence is
        # ambiguous, an explicit marker is searchable.
        self.assertIn("UNANNOTATED", self._header())

    def test_multiline_annotation_body_stays_commented(self):
        h = self._header(notes=[{
            "title": "t", "body": "line one\nline two", "tags": [],
            "status": "partial", "by": "a", "date": "2026-07-30",
        }])
        self.assertEqual(h.count("/*"), 1)
        self.assertEqual(h.count("*/"), 1)
        self.assertIn("line one", h)
        self.assertIn("line two", h)


class TestRenderFunction(unittest.TestCase):
    def test_body_is_normalized_and_header_prepended(self):
        body = "int __usercall sub_4ACDA0@<eax>(int a1@<edi>)\n{\n  return a1;\n}\n"
        out = rn.render_function(header="/* H */\n", body=body)
        self.assertTrue(out.startswith("/* H */\n"))
        self.assertNotIn("__usercall", out)
        self.assertNotIn("@<", out)

    def test_the_corpus_banner_line_is_dropped(self):
        # Left in place it is the NEAREST comment and becomes the whole
        # docstring, hiding the header behind it.
        body = ("// sub_4ACDA0 @ 0x4ACDA0\n"
                "int sub_4ACDA0(int a1)\n{\n  return a1;\n}\n")
        out = rn.render_function(header="/* H */\n", body=body)
        self.assertNotIn("// sub_4ACDA0 @ 0x4ACDA0", out)
        self.assertTrue(out.startswith("/* H */\nint sub_4ACDA0"))

    def test_a_hex_rays_remark_moves_into_the_header_block(self):
        body = ("// sub_1 @ 0x1\n// attributes: thunk\n"
                "int sub_1(int a1)\n{\n  return a1;\n}\n")
        out = rn.render_function(header="/*\n * H\n */\n", body=body)
        self.assertEqual(out.count("//"), 0)
        head, _, rest = out.partition("*/\n")
        self.assertIn("attributes: thunk", head)        # inside the block
        self.assertTrue(rest.startswith("int sub_1("))  # nothing left between

    def test_failed_function_becomes_a_valid_c_stub(self):
        raw = ("// sub_1 @ 0x1\n"
               "// DECOMPILATION FAILED: MERR_BADSP\n"
               "0x1  mov eax, 1\n0x3  retn\n")
        out = rn.render_failed_function(header="/* H */\n", name="sub_1", raw=raw)
        self.assertIn("void sub_1(", out)          # a definition the parser sees
        self.assertIn("MERR_BADSP", out)           # the reason survives
        self.assertIn("mov eax, 1", out)           # the disassembly survives
        self.assertNotIn("\n0x1  mov", out)        # but not as bare code
```

- [ ] **Step 2: Запустить, убедиться, что падает**

```bash
python3 -m unittest tools.tests.test_recon_normalize -v
```

Ожидается: `AttributeError: module 'recon_normalize' has no attribute 'build_header'`.

- [ ] **Step 3: Реализовать**

Дописать в `tools/recon_normalize.py`:

```python
# Everything the corpus body puts above the declaration: the `// <name> @ <ea>`
# banner and, on some functions, a Hex-Rays remark (`// attributes: thunk`).
_LEADING_COMMENTS = re.compile(r"\A(?://[^\n]*\n)+")
# The banner's text alone (the `//` already stripped).
_BANNER = re.compile(r"\A\S+\s*@\s*0[xX][0-9A-Fa-f]+\Z")


def _comment(lines):
    """Wrap the header lines in ONE block comment.

    MEASURED, and the reason this is not a run of `//` lines: a `/* ... */`
    above a definition becomes Function.docstring WHOLE; a run of `//` lines
    contributes only its LAST line; and a `//` line following a block comment
    wins outright, discarding the block.

    Any `*/` in the free text is escaped -- otherwise an annotation quoting one
    would close the header early, truncating the docstring and spilling the
    rest into the C source as code.
    """
    out = ["/*"]
    for ln in lines:
        text = ln.rstrip().replace("*/", "* /")
        out.append(" * " + text if text else " *")
    out.append(" */")
    return "\n".join(out) + "\n"


def build_header(ea, name, size, status, demangled, callers, callees, strings, notes):
    """The block comment placed directly above the function.

    MEASURED: a comment in this position becomes Function.docstring in the graph
    and is BM25-indexed. That is why the IDA call graph, the referenced strings
    and the accumulated annotations all go HERE -- it makes them searchable
    without a second index.

    ORDER MATTERS. The stored docstring is TRUNCATED at ~500 characters, so
    whatever sits at the end of a long header is simply not queryable. The
    knowledge -- KNOWN / UNANNOTATED -- therefore comes FIRST, right after the
    identity line: "which functions are already understood" is the question the
    index exists to answer, while the call graph is also reachable through the
    CALLS edges and the raw corpus.
    """
    lines = [f"{name} @ {ea}  size={size}  status={status}"]
    if demangled and demangled != name:
        lines.append(f"demangled: {demangled}")
    if notes:
        for rec in notes:
            lines.append(f"KNOWN: {rec['title']}  [{rec['status']}]"
                         f"  tags={','.join(rec['tags']) or '-'}"
                         f"  by {rec['by']} on {rec['date']}")
            for bl in rec["body"].splitlines():
                lines.append("  " + bl)
            lines.append("")
    else:
        lines.append("UNANNOTATED: nobody has recorded what this function does yet.")
    if callers:
        lines.append("callers: " + ", ".join(f"{n}({e})" for e, n in callers[:24]))
        if len(callers) > 24:
            lines.append(f"  ... and {len(callers) - 24} more callers")
    else:
        lines.append("callers: NONE in the direct call graph "
                     "(may still be reached through a vtable slot)")
    if callees:
        lines.append("callees: " + ", ".join(f"{n}({e})" for e, n in callees[:24]))
        if len(callees) > 24:
            lines.append(f"  ... and {len(callees) - 24} more callees")
    if strings:
        lines.append("strings: " + ", ".join(repr(s) for s in strings[:12]))
        if len(strings) > 12:
            lines.append(f"  ... and {len(strings) - 12} more strings")
    return _comment(lines)


def _merge_into_block(header, lines):
    """Move `lines` inside the header's block comment, just before its close."""
    cut = header.rindex("*/")
    extra = "".join(" * " + ln.replace("*/", "* /") + "\n" for ln in lines)
    return header[:cut].rstrip() + "\n" + extra + header[cut:]


def render_function(header, body):
    """Header + normalized body, ready to be written into the index tree.

    NOTHING may be left between the header and the declaration: the indexer
    takes the NEAREST comment as the docstring, so a single surviving `//` line
    discards the whole header. The banner is dropped -- it only repeats what the
    node already knows -- and any real remark is folded into the header block,
    where it stays searchable.
    """
    match = _LEADING_COMMENTS.match(body)
    if match:
        body = body[match.end():]
        remarks = [ln[2:].strip() for ln in match.group(0).splitlines()]
        remarks = [r for r in remarks if r and not _BANNER.match(r)]
        if remarks:
            header = _merge_into_block(header, remarks)
    return header + to_valid_c(body)


def render_failed_function(header, name, raw):
    """Hex-Rays could not decompile this one. Emit a VALID C definition anyway,
    with the reason and the raw disassembly inside a comment, so the function
    still exists as a node in the graph instead of silently disappearing --
    which would read as 'no such function' rather than 'we could not decompile
    it'. Three functions in the kdgame corpus are in this state.
    """
    safe = raw.replace("*/", "* /")
    return (
        header
        + f"void {name}(void)\n{{\n"
        + "  /* DECOMPILATION FAILED -- raw disassembly follows:\n"
        + "".join("     " + ln.rstrip() + "\n" for ln in safe.splitlines())
        + "  */\n}\n"
    )
```

- [ ] **Step 4: Запустить тесты**

```bash
python3 -m unittest discover -s tools/tests -t . -v
```

Ожидается: `Ran 28 tests` / `OK`.

- [ ] **Step 5: Коммит**

```bash
git add tools/recon_normalize.py tools/tests/test_recon_normalize.py
git commit -m "tools: stamp metadata + annotations into a header that becomes the docstring"
```

---

## Task 5: CLI сборки дерева и первый замер на 1000 функциях

**Files:**
- Modify: `tools/recon_normalize.py`
- Modify: `tools/tests/test_recon_normalize.py`

- [ ] **Step 1: Написать падающий тест**

Дописать в `tools/tests/test_recon_normalize.py`. В начало файла, сразу после `import os`, добавить:

```python
import json
import tempfile
```

```python
class TestBuildTree(unittest.TestCase):
    def _corpus(self, root):
        os.makedirs(os.path.join(root, "code"))
        os.makedirs(os.path.join(root, "code_failed"))
        with open(os.path.join(root, "meta.json"), "w") as fh:
            json.dump({"sha256": "abc123"}, fh)
        with open(os.path.join(root, "functions.tsv"), "w") as fh:
            fh.write("0x4ACDA0\t96\t.text\tdecompiled\tsub_4ACDA0\tsub_4ACDA0\n")
            fh.write("0x418890\t32\t.text\tfailed\tsub_418890\tsub_418890\n")
        open(os.path.join(root, "callgraph.tsv"), "w").close()
        open(os.path.join(root, "strings.tsv"), "w").close()
        with open(os.path.join(root, "code", "004ACDA0_sub_4ACDA0.c"), "w") as fh:
            fh.write("// sub_4ACDA0 @ 0x4ACDA0\n"
                     "int __usercall sub_4ACDA0@<eax>(int a1@<edi>)\n{\n  return a1;\n}\n")
        with open(os.path.join(root, "code_failed", "00418890_sub_418890.txt"), "w") as fh:
            fh.write("// sub_418890 @ 0x418890\n"
                     "// DECOMPILATION FAILED: MERR_BADSP\n0x418890  mov eax, 1\n")
        return root

    def test_every_function_gets_exactly_one_output_file(self):
        with tempfile.TemporaryDirectory() as d:
            corpus_dir = self._corpus(os.path.join(d, "kdgame"))
            out = os.path.join(d, "out")
            n = rn.build_tree(corpus_dir, out, notes_path=None)
            self.assertEqual(n, 2)
            produced = []
            for dirpath, _, files in os.walk(out):
                produced += [f for f in files if f.endswith(".c")]
            self.assertEqual(len(produced), 2)

    def test_output_is_valid_c_and_carries_the_header(self):
        with tempfile.TemporaryDirectory() as d:
            corpus_dir = self._corpus(os.path.join(d, "kdgame"))
            out = os.path.join(d, "out")
            rn.build_tree(corpus_dir, out, notes_path=None)
            text = ""
            for dirpath, _, files in os.walk(out):
                for f in files:
                    if "4ACDA0" in f:
                        text = open(os.path.join(dirpath, f)).read()
            self.assertIn("size=96", text)
            self.assertNotIn("__usercall", text)
            self.assertNotIn("@<", text)

    def test_rebuild_is_idempotent(self):
        with tempfile.TemporaryDirectory() as d:
            corpus_dir = self._corpus(os.path.join(d, "kdgame"))
            out = os.path.join(d, "out")
            rn.build_tree(corpus_dir, out, notes_path=None)
            first = {}
            for dirpath, _, files in os.walk(out):
                for f in files:
                    first[f] = open(os.path.join(dirpath, f)).read()
            rn.build_tree(corpus_dir, out, notes_path=None)
            second = {}
            for dirpath, _, files in os.walk(out):
                for f in files:
                    second[f] = open(os.path.join(dirpath, f)).read()
            self.assertEqual(first, second)

    def test_stale_files_from_a_previous_build_are_removed(self):
        with tempfile.TemporaryDirectory() as d:
            corpus_dir = self._corpus(os.path.join(d, "kdgame"))
            out = os.path.join(d, "out")
            os.makedirs(out)
            open(os.path.join(out, "ghost.c"), "w").write("void ghost(void){}\n")
            rn.build_tree(corpus_dir, out, notes_path=None)
            self.assertFalse(os.path.exists(os.path.join(out, "ghost.c")))

    def test_limit_takes_the_first_n_functions_by_address(self):
        with tempfile.TemporaryDirectory() as d:
            corpus_dir = self._corpus(os.path.join(d, "kdgame"))
            out = os.path.join(d, "out")
            n = rn.build_tree(corpus_dir, out, notes_path=None, limit=1)
            self.assertEqual(n, 1)
```

- [ ] **Step 2: Запустить, убедиться, что падает**

```bash
python3 -m unittest tools.tests.test_recon_normalize -v
```

Ожидается: `AttributeError: module 'recon_normalize' has no attribute 'build_tree'`.

- [ ] **Step 3: Реализовать**

Сначала заменить блок импортов в начале `tools/recon_normalize.py` (сейчас там только `import re`) на:

```python
import argparse
import os
import re
import shutil
import sys
import time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import recon_corpus
import recon_note
```

Затем дописать в конец файла:

```python
def _bucket_for(ea):
    """Group functions into 64 KiB address buckets. Purely so that path_filter
    in the search tools can scope a query to a region of the binary, and so no
    single directory holds 10k files."""
    return f"seg_{(int(ea, 16) >> 16) << 16:08X}"


def build_tree(corpus_dir, out_dir, notes_path, limit=0):
    """Write the indexable C tree. Returns the number of functions written.

    The tree is DERIVED: it is wiped and rebuilt every time, so it can never
    drift from the corpus. Nothing here belongs in git.
    """
    corpus = recon_corpus.Corpus(corpus_dir)
    notes = recon_note.load(notes_path, sha256=corpus.sha256) if notes_path else {}

    if os.path.isdir(out_dir):
        shutil.rmtree(out_dir)
    os.makedirs(out_dir)

    eas = sorted(corpus.functions, key=lambda x: int(x, 16))
    if limit:
        eas = eas[:limit]

    written = 0
    for ea in eas:
        fn = corpus.functions[ea]
        body_path = corpus.body_path(ea)
        if body_path is None:
            continue
        raw = open(body_path, encoding="utf-8", errors="replace").read()
        header = build_header(
            ea=ea, name=fn.name, size=fn.size, status=fn.status,
            demangled=fn.demangled, callers=corpus.callers_of(ea),
            callees=corpus.callees_of(ea), strings=corpus.strings_of(ea),
            notes=notes.get(ea, []),
        )
        if fn.status == "failed":
            text = render_failed_function(header, fn.name, raw)
        else:
            text = render_function(header, raw)

        bucket = os.path.join(out_dir, _bucket_for(ea))
        os.makedirs(bucket, exist_ok=True)
        safe = "".join(c if c.isalnum() or c in "_." else "_" for c in fn.name)[:100]
        with open(os.path.join(bucket, f"{int(ea, 16):08X}_{safe}.c"), "w",
                  encoding="utf-8") as fh:
            fh.write(text)
        written += 1
    return written


def main():
    ap = argparse.ArgumentParser(description=__doc__,
                                 formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--target", default="kdgame", help="corpus stem, e.g. kdgame")
    ap.add_argument("--cache-root", default=None)
    ap.add_argument("--limit", type=int, default=0,
                    help="only the first N functions by address (for timing runs)")
    ap.add_argument("--out", default=None,
                    help="default: <corpus>/index_src")
    args = ap.parse_args()

    corpus_dir = recon_corpus.cache_dir_for(args.target, args.cache_root)
    out_dir = args.out or os.path.join(corpus_dir, "index_src")
    notes_path = recon_note.annotations_path(args.target)

    t0 = time.time()
    n = build_tree(corpus_dir, out_dir, notes_path, limit=args.limit)
    notes = recon_note.load(notes_path)
    print(f"wrote {n} functions to {out_dir} in {time.time() - t0:.1f}s")
    print(f"annotations merged in: {sum(len(v) for v in notes.values())} "
          f"on {len(notes)} function(s)")
    print(f"index it with: index_repository(repo_path='{out_dir}', mode='fast')")


if __name__ == "__main__":
    main()
```

- [ ] **Step 4: Запустить тесты**

```bash
python3 -m unittest discover -s tools/tests -t . -v
```

Ожидается: `Ran 28 tests` / `OK`.

- [ ] **Step 5: Собрать дерево на 1000 функций и замерить**

```bash
python3 tools/recon_normalize.py --target kdgame --limit 1000 --out /tmp/kdr_index_1000
find /tmp/kdr_index_1000 -name '*.c' | wc -l
```

Ожидается: ровно `1000`.

- [ ] **Step 6: Проиндексировать срез и проверить нулевую потерю**

Через MCP (`git init` в каталоге не нужен — сервер индексирует и не-git-дерево, это проверено):

```
index_repository(repo_path="/tmp/kdr_index_1000", mode="fast")
query_graph(project="tmp-kdr_index_1000", query="MATCH (f:Function) RETURN count(f) AS functions")
```

Ожидается: `1000`. Если меньше — **не идти дальше**: найти уцелевший артефакт Hex-Rays, добавить регулярку и тест в Task 2, повторить. Кандидаты, присутствующие в корпусе: `__PAIR__` (14 файлов), `MEMORY[` (9), `_UNKNOWN` (4).

- [ ] **Step 7: Записать замер в план**

Дописать в конец этого файла, в раздел «Журнал замеров»: время сборки дерева, время индексации, полученное число `Function`.

- [ ] **Step 8: Коммит**

```bash
git add tools/recon_normalize.py tools/tests/test_recon_normalize.py \
        docs/superpowers/plans/2026-07-30-recon-graph-index.md
git commit -m "tools: build the indexable C tree; 1000-function slice indexes with zero loss"
```

---

## Task 6: Полная индексация `kdgame.exe` — критерий №1

**Files:**
- Modify: `docs/superpowers/plans/2026-07-30-recon-graph-index.md` (журнал замеров)

- [ ] **Step 1: Собрать полное дерево**

```bash
python3 tools/recon_normalize.py --target kdgame
find ~/.cache/kdr-recon/kdgame/index_src -name '*.c' | wc -l
```

Ожидается: `10041` (10038 декомпилированных + 3 провалившихся; функции без файла тела пропускаются, их быть не должно). Если число меньше 10041 — выяснить, у каких `ea` нет файла тела, и записать причину.

- [ ] **Step 2: Проиндексировать**

```
index_repository(repo_path="/Users/petrpopov/.cache/kdr-recon/kdgame/index_src", mode="fast")
```

- [ ] **Step 3: Проверить критерий №1**

```
query_graph(project="<имя из ответа index_repository>",
            query="MATCH (f:Function) RETURN count(f) AS functions")
```

Ожидается: **10041**. Это критерий №1 из спеки §7. Baseline без нормализации — около 7200.

- [ ] **Step 4: Проверить, что аннотация доехала до графа**

```
query_graph(project="<имя проекта>",
            query="MATCH (f:Function) WHERE f.name = 'sub_4ACDA0' RETURN f.name, f.docstring")
```

Ожидается: `docstring` содержит `KNOWN: gamma ramp builder` и `1/gamma`.

- [ ] **Step 5: Измерить расхождение графа вызовов с IDA (риск из спеки §8)**

```bash
python3 - <<'PY'
import sys; sys.path.insert(0,'tools')
import recon_corpus
c = recon_corpus.Corpus(recon_corpus.cache_dir_for('kdgame'))
edges = sum(len(v) for v in c._callees.values())
print('IDA direct call edges:', edges)
PY
```

Затем:

```
query_graph(project="<имя проекта>", query="MATCH ()-[r:CALLS]->() RETURN count(r) AS calls")
```

Записать оба числа и их отношение в «Журнал замеров». Расхождение не является провалом —
точные данные остаются доступны через `recon_query.py callers` и через шапку функции; цель
шага в том, чтобы величина была **известна**, а не предполагалась.

- [ ] **Step 6: Коммит журнала**

```bash
git add docs/superpowers/plans/2026-07-30-recon-graph-index.md
git commit -m "docs: record the full-corpus index measurements (criterion 1)"
```

---

## Task 7: Обход RTTI → `vtables.tsv`

**Files:**
- Create: `tools/recon_vtables.py`

Единственная задача, требующая IDA. **Перед запуском обязательно:**

```bash
pgrep -fl "idapro|ida_dump.py|pe_recon.py|recon_index.py|recon_vtables.py"
```

Пусто — можно. Иначе ждать: два idalib-процесса на одной базе её портят.

- [ ] **Step 1: Написать скрипт**

Создать `tools/recon_vtables.py`:

```python
#!/usr/bin/env python3
"""Walk MSVC vtables and emit them as data the graph index can consume.

WHY: the corpus call graph is built from direct call xrefs only, so anything
reached through a C++ vtable slot is INVISIBLE. Two static recon rounds on the
"roof" questions died on exactly this, and a third was abandoned after 71 tool
calls with nothing to report. rtti.tsv already gives 990 vftable addresses (all
990 rows are vftables; the type_descriptor regex never matches). This walks the
slots behind each of them.

Emits:
  vtables.tsv          class  vtable_ea  slot_index  func_ea  func_name
  index_src/_vtables/  one .c per class: a struct of function pointers, so the
                       graph index links class -> slot -> implementation itself.

Run (needs .venv-ida, and NOTHING else touching IDA at the same time):
  .venv-ida/bin/python tools/recon_vtables.py --target kdgame
"""
import argparse
import os
import sys

import idapro  # MUST be first

import ida_auto
import ida_bytes
import ida_funcs
import ida_name
import idc

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import recon_corpus

MAX_SLOTS = 512  # a runaway guard; the largest real vtable here is far smaller


def read_slots(vtable_ea):
    """Read consecutive function pointers starting at vtable_ea.

    Stop at the first dword that is not the start of a known function, or at the
    first address that carries its OWN name -- that is the next vftable or RTTI
    object, and the current table ended one slot earlier. Both conditions are
    needed: vftables in this binary sit as close as 8 bytes apart
    (0x6859C4 and 0x6859CC), so a length heuristic alone would run them together.
    """
    slots = []
    ea = vtable_ea
    for i in range(MAX_SLOTS):
        if i > 0 and ida_name.get_name(ea):
            break
        ptr = ida_bytes.get_dword(ea)
        f = ida_funcs.get_func(ptr)
        if f is None or f.start_ea != ptr:
            break
        slots.append((i, ptr, ida_funcs.get_func_name(ptr) or f"sub_{ptr:X}"))
        ea += 4
    return slots


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--target", default="kdgame")
    ap.add_argument("--cache-root", default=None)
    args = ap.parse_args()

    cache_dir = recon_corpus.cache_dir_for(args.target, args.cache_root)
    corpus = recon_corpus.Corpus(cache_dir)

    rtti_path = os.path.join(cache_dir, "rtti.tsv")
    vftables = []
    with open(rtti_path, encoding="utf-8") as fh:
        for line in fh:
            parts = line.rstrip("\n").split("\t")
            if len(parts) >= 3 and parts[1] == "vftable":
                vftables.append((parts[0], parts[2]))
    print(f"{len(vftables)} vftables from rtti.tsv")

    persistent_copy = os.path.join(cache_dir, "bin",
                                   os.path.basename(corpus.meta["source_path"]))
    print(f"opening {persistent_copy} (should reopen the saved database in seconds)")
    idapro.open_database(persistent_copy, True)
    ida_auto.auto_wait()

    rows = []
    empty = 0
    for cls, ea_hex in vftables:
        slots = read_slots(int(ea_hex, 16))
        if not slots:
            empty += 1
        for idx, fea, fname in slots:
            rows.append((cls, ea_hex, idx, f"0x{fea:X}", fname))

    out = os.path.join(cache_dir, "vtables.tsv")
    with open(out, "w", encoding="utf-8") as fh:
        for r in rows:
            fh.write("\t".join(str(c) for c in r) + "\n")

    idapro.close_database(False)  # read-only pass; do not rewrite the database

    classes = len({r[0] for r in rows})
    print("=" * 60)
    print(f"vftables walked : {len(vftables)}")
    print(f"  ... with 0 slots recovered: {empty}")
    print(f"classes with slots: {classes}")
    print(f"slots total     : {len(rows)}")
    print(f"written         : {out}")


if __name__ == "__main__":
    main()
```

- [ ] **Step 2: Запустить**

```bash
pgrep -fl "idapro|ida_dump.py|pe_recon.py|recon_index.py" || echo "clear to run"
.venv-ida/bin/python tools/recon_vtables.py --target kdgame
```

Ожидается: `990 vftables from rtti.tsv`, база открывается за секунды (в `meta.json` записано `db_open_seconds: 0.9`), и непустой `vtables.tsv`.

- [ ] **Step 3: Проверить руками на известном классе**

```bash
awk -F'\t' '$1=="GameScreen"' ~/.cache/kdr-recon/kdgame/vtables.tsv | head -50
awk -F'\t' '$1=="GameScreen"' ~/.cache/kdr-recon/kdgame/vtables.tsv | wc -l
```

`HANDOFF.md` (открытый вопрос №6) утверждает, что у `GameScreen` **43 слота** — это было
посчитано вручную в предыдущей сессии. Если обход даёт 43, метод подтверждён независимо.
Другое число — не обязательно ошибка, но его надо объяснить, а не замолчать: записать
фактическое число и причину расхождения.

- [ ] **Step 4: Записать покрытие**

Добавить в «Журнал замеров»: сколько vftable дали 0 слотов, сколько классов и слотов всего.
Риск из спеки §8 — RTTI покрывает не все классы; величина должна быть измерена.

- [ ] **Step 5: Коммит**

```bash
git add tools/recon_vtables.py docs/superpowers/plans/2026-07-30-recon-graph-index.md
git commit -m "tools: walk MSVC vtables from RTTI into vtables.tsv"
```

---

## Task 8: Vtable как C-структуры — критерий №2

**Files:**
- Modify: `tools/recon_normalize.py`
- Modify: `tools/tests/test_recon_normalize.py`

- [ ] **Step 1: Написать падающий тест**

Дописать в `tools/tests/test_recon_normalize.py`:

```python
class TestVtableEmission(unittest.TestCase):
    ROWS = [
        ("GameScreen", "0x6857A4", 0, "0x461C70", "sub_461C70"),
        ("GameScreen", "0x6857A4", 1, "0x461D00", "sub_461D00"),
        ("GameScreen::MessageWindow", "0x685854", 0, "0x462000", "sub_462000"),
    ]

    def test_one_file_per_class(self):
        with tempfile.TemporaryDirectory() as d:
            n = rn.write_vtable_files(self.ROWS, d)
            self.assertEqual(n, 2)
            produced = sorted(os.listdir(d))
            self.assertEqual(len(produced), 2)

    def test_file_is_valid_c_with_a_pointer_per_slot(self):
        with tempfile.TemporaryDirectory() as d:
            rn.write_vtable_files(self.ROWS, d)
            text = ""
            for f in os.listdir(d):
                if "MessageWindow" not in f and "GameScreen" in f:
                    text = open(os.path.join(d, f)).read()
            self.assertIn("void sub_461C70(void);", text)   # forward declaration
            self.assertIn("sub_461C70,", text)              # slot 0 initialiser
            self.assertIn("slot 0", text)                   # slot index is greppable
            self.assertIn("0x6857A4", text)                 # vtable address
            self.assertTrue(text.count("{") == text.count("}"))

    def test_nested_class_name_is_sanitized_into_a_filename(self):
        with tempfile.TemporaryDirectory() as d:
            rn.write_vtable_files(self.ROWS, d)
            names = os.listdir(d)
            self.assertTrue(any("MessageWindow" in n for n in names))
            self.assertTrue(all(":" not in n for n in names))
```

- [ ] **Step 2: Запустить, убедиться, что падает**

```bash
python3 -m unittest tools.tests.test_recon_normalize -v
```

Ожидается: `AttributeError: module 'recon_normalize' has no attribute 'write_vtable_files'`.

- [ ] **Step 3: Реализовать**

Дописать в `tools/recon_normalize.py`:

```python
def write_vtable_files(rows, out_dir):
    """Emit one C file per class from vtables.tsv rows.

    Each vtable becomes a struct of function pointers. The point is NOT to
    produce compilable code -- it is that the graph indexer resolves each
    initialiser to the function it names, so "who implements slot N of
    GameScreen" becomes an ordinary graph query. That question is what two
    static recon rounds failed to answer.

    rows: iterable of (class, vtable_ea, slot_index, func_ea, func_name)
    """
    by_class = {}
    for cls, vt_ea, slot, fea, fname in rows:
        by_class.setdefault((cls, vt_ea), []).append((int(slot), fea, fname))

    os.makedirs(out_dir, exist_ok=True)
    for (cls, vt_ea), slots in by_class.items():
        slots.sort()
        safe = "".join(c if c.isalnum() or c == "_" else "_" for c in cls)[:120]
        lines = [
            f"// vtable of {cls} @ {vt_ea}  ({len(slots)} slots)",
            f"// Generated from vtables.tsv by tools/recon_vtables.py.",
            f"// Each entry is a virtual method: the call site reaches it through",
            f"// `call [reg + 4*slot]`, which no direct-call graph can see.",
            "",
        ]
        seen = set()
        for _, _, fname in slots:
            if fname not in seen:
                lines.append(f"void {fname}(void);")
                seen.add(fname)
        lines += ["", f"void *vtable_{safe}[] = {{"]
        for slot, fea, fname in slots:
            lines.append(f"    {fname},   // slot {slot} @ {fea}")
        lines += ["};", ""]
        with open(os.path.join(out_dir, f"vtable_{safe}.c"), "w",
                  encoding="utf-8") as fh:
            fh.write("\n".join(lines))
    return len(by_class)
```

И подключить к `build_tree` — вставить перед `return written`:

```python
    vtables_tsv = os.path.join(corpus.path, "vtables.tsv")
    if os.path.isfile(vtables_tsv) and not limit:
        rows = []
        with open(vtables_tsv, encoding="utf-8") as fh:
            for line in fh:
                parts = line.rstrip("\n").split("\t")
                if len(parts) >= 5:
                    rows.append(tuple(parts[:5]))
        n_cls = write_vtable_files(rows, os.path.join(out_dir, "_vtables"))
        print(f"  + {n_cls} vtable files from {len(rows)} slots")
```

- [ ] **Step 4: Запустить тесты**

```bash
python3 -m unittest discover -s tools/tests -t . -v
```

Ожидается: `Ran 31 tests` / `OK`.

- [ ] **Step 5: Пересобрать и переиндексировать**

```bash
python3 tools/recon_normalize.py --target kdgame
find ~/.cache/kdr-recon/kdgame/index_src/_vtables -name '*.c' | wc -l
```

Затем:

```
index_repository(repo_path="/Users/petrpopov/.cache/kdr-recon/kdgame/index_src", mode="fast")
```

- [ ] **Step 6: Проверить критерий №2 одним запросом**

```
query_graph(project="<имя проекта>", query="
  MATCH (v:Variable)-[:CALLS|USAGE]->(f:Function)
  WHERE v.name = 'vtable_GameScreen'
  RETURN f.name LIMIT 60")
```

Если рёбра от массива-инициализатора не строятся, использовать текстовый путь, который
работает независимо от того, как индексатор трактует инициализатор массива:

```
search_code(project="<имя проекта>", pattern="vtable of GameScreen", mode="full", limit=1)
```

> **ИЗМЕРЕНО, форма выше НЕВЕРНА** (см. журнал, шаг 8.6): под неё подходят 19 файлов
> (все вложенные `GameScreen::*`), и вернётся не тот класс. Рабочая форма — с `path_filter`:
> ```
> search_code(project="<имя проекта>", pattern="vtable of GameScreen @",
>             path_filter="_vtables/vtable_GameScreen\.c$", mode="full", limit=1)
> ```

**Критерий №2 считается выполненным, если ответ «кто реализует слот N класса `GameScreen`»
получен ОДНИМ запросом.** Записать, каким именно, в «Журнал замеров».

Если ни один вариант не даёт ответа — сработало условие отката из спеки §7: зафиксировать
это, оставить `vtables.tsv` как самостоятельно полезную таблицу (её можно грепать) и перейти
к Task 9 без vtable-графа.

- [ ] **Step 7: Коммит**

```bash
git add tools/recon_normalize.py tools/tests/test_recon_normalize.py \
        docs/superpowers/plans/2026-07-30-recon-graph-index.md
git commit -m "tools: emit vtables as C structs so slot -> implementation is one query"
```

---

## Task 9: Боевая проверка — вопрос по крышам (критерий №3)

**Files:**
- Modify: `recon/annotations/kdgame.jsonl`
- Modify: `docs/superpowers/plans/2026-07-30-recon-graph-index.md`

Это единственная задача, где результат неизвестен заранее. **Жёсткий бюджет: 15 запросов.**
Не сходится за 15 — записать UNRESOLVED и остановиться. Брошенный третий раунд сделал 71
вызов и не отчитался ничем; повторять это запрещено.

- [ ] **Step 1: Выбрать вопрос**

Взять **обработчик клика виджета `"roof"`**: `GameScreen` ctor `0x461C70`, поля `+0xCC`/`+0xD0`
(`HANDOFF.md`, открытый вопрос №6). Лид, оставшийся с прошлого раза, — класс
`GameScreenController` (vftable `0x69373C`).

- [ ] **Step 2: Задать вопросы графу**

Разрешённые формы (считать каждый вызов):

```
search_graph(project="<имя>", query="roof widget click handler")
query_graph(project="<имя>", query="MATCH (f:Function) WHERE f.docstring CONTAINS '0xCC' RETURN f.name LIMIT 40")
search_code(project="<имя>", pattern="vtable of GameScreenController", mode="full", limit=1)
search_code(project="<имя>", pattern="\\+ 0xCC\\)", regex=true, limit=20)
```

- [ ] **Step 3: Записать исход как аннотацию — в любом случае**

Успех:

```bash
python3 tools/recon_note.py add --target kdgame --ea <НАЙДЕННЫЙ_АДРЕС> \
  --title "roof widget click handler" \
  --body "<чем именно доказано: слот N vtable GameScreenController, читает +0xCC, ...>" \
  --tags roof,ui,gamescreen --status understood --by claude
```

Неудача — записать это тоже, на конструктор, чтобы следующий агент не начинал с нуля:

```bash
python3 tools/recon_note.py add --target kdgame --ea 0x461C70 \
  --title "roof widget click handler: UNRESOLVED after the graph index" \
  --body "Checked: <перечислить проверенное>. Not found because <причина>. Next lead: <или 'needs dynamic analysis of a running original, which is blocked by the same crash as the pixel gate'>." \
  --tags roof,ui,unresolved --status unresolved --by claude
```

- [ ] **Step 4: Записать замер (критерий №4)**

В «Журнал замеров»: сколько запросов ушло, каких, и исход. Это и есть сравнение «до/после» —
эталон для сравнения известен: три предыдущих раунда, последний из них 71 вызов и нулевой
результат.

- [ ] **Step 5: Пересобрать дерево, чтобы новая аннотация попала в индекс**

```bash
python3 tools/recon_normalize.py --target kdgame
```

- [ ] **Step 6: Коммит**

```bash
git add recon/annotations/kdgame.jsonl docs/superpowers/plans/2026-07-30-recon-graph-index.md
git commit -m "recon: record the roof-widget outcome as a durable annotation"
```

---

## Task 10: Документация и новая точка входа агента

**Files:**
- Modify: `docs/04-recon-corpus.md`
- Modify: `CLAUDE.md`
- Modify: `HANDOFF.md`

- [ ] **Step 1: Переписать точку входа в `docs/04-recon-corpus.md`**

Добавить новый раздел сразу после «The fix», текстом:

```markdown
## Порядок для агента (с 2026-07-30)

1. **Граф** — `search_graph` / `search_code` / `query_graph` по проекту
   `<ИМЯ_ПРОЕКТА>` (подставить точное имя, которое вернул `index_repository` в задаче 6.2 и
   которое записано в журнале замеров; сервер выводит его из пути, а не задаёт руками).
   Отсюда начинается любой вопрос:
   поиск по смыслу, callers/callees, что уже разобрано (`docstring`), какие функции
   сидят в слотах vtable класса.
2. **Полное тело** — `recon_query.py func <name|addr>`. Граф даёт карту и шапку;
   за полным псевдокодом идти сюда. Здесь ОРИГИНАЛЬНЫЙ текст, без нормализации.
3. **IDA** — только за тем, чего нет ни там, ни там: MAP_EMIT ABI-оракл, типы и
   структуры, свежая база для неиндексированного бинарника.

Индекс — производное. Пересобрать после новых аннотаций или переиндексации корпуса:

    python3 tools/recon_normalize.py --target kdgame
    # затем index_repository(repo_path=".../index_src", mode="fast")

Аннотации живут в git (`recon/annotations/kdgame.jsonl`) и переживают `--rebuild`:

    python3 tools/recon_note.py list --target kdgame --status unresolved
    python3 tools/recon_note.py add  --target kdgame --ea 0x... --title ... --status ...

**Записывай исход всегда — и успех, и UNRESOLVED.** Ненаписанный отрицательный результат
означает, что следующий агент повторит тот же провал.
```

- [ ] **Step 2: Дописать «Известные ограничения» туда же**

```markdown
## Что даёт граф, а что нет

* Граф вызовов в индексе восстановлен из ТЕКСТА псевдокода и не совпадает с IDA точно
  (измерено: см. журнал в `docs/superpowers/plans/2026-07-30-recon-graph-index.md`).
  Точные прямые вызовы — в шапке каждой функции и в `recon_query.py callers`.
* Псевдокод — один непроверенный проход Hex-Rays. Находка из графа не становится фактом
  без подтверждения по дизассемблеру (`code_failed/`, `ida_dump.py`) или по данным.
  Проект уже дважды обжигался на этом: аргументы `powf` в гамма-рампе и SSE-цикл.
* Vtable восстановлены из MSVC RTTI и покрывают не все классы — покрытие в журнале.
```

- [ ] **Step 3: Обновить `CLAUDE.md`**

В разделе «Как гонять IDA headless» заменить абзац, начинающийся с «⭐ **Дефолт для
recon-вопросов по уже проиндексированному бинарнику — `tools/recon_query.py`, НЕ IDA.**»,
на следующий (сохранив идущее следом предупреждение про `pgrep` и одновременные
idalib-процессы — оно остаётся в силе):

```markdown
- **⭐ Дефолт для recon-вопросов по `kdgame.exe` — ГРАФ, а не грепы и не IDA.** Три шага, в
  строгом порядке: **(1) граф** — `search_graph`/`search_code`/`query_graph` по проекту
  `<ИМЯ_ПРОЕКТА>` (`codebase-memory-mcp`): поиск по смыслу, callers/callees, что уже
  разобрано (лежит в `docstring` каждой функции), какие функции сидят в слотах vtable
  класса; **(2) полное тело** — `tools/recon_query.py func <name|addr>`, здесь оригинальный
  псевдокод без нормализации; **(3) IDA** — только за тем, чего нет ни там, ни там:
  MAP_EMIT ABI-оракл, типы/структуры, свежая база для неиндексированного бинарника.
  Индекс — производное от корпуса, пересобирается `python3 tools/recon_normalize.py
  --target kdgame` + `index_repository`. Накопленные знания агентов — в git,
  `recon/annotations/kdgame.jsonl`, правятся через `tools/recon_note.py`; **записывай исход
  всегда, включая UNRESOLVED** — ненаписанный отрицательный результат означает, что
  следующий агент повторит тот же провал. Подробности: `docs/04-recon-corpus.md`.
```

- [ ] **Step 4: Обновить `HANDOFF.md`**

Заменить весь раздел «### Planned next session (user-approved): attack the *search* cost»
(таблицу узких мест, нумерованный список 1–6 и два структурных решения) на:

```markdown
### Attacking the *search* cost — DONE, and re-scoped along the way

Spec: `docs/superpowers/specs/2026-07-30-recon-graph-index-design.md`.
Plan + measurements: `docs/superpowers/plans/2026-07-30-recon-graph-index.md`.

**What was built.** The corpus is now indexed as a graph in `codebase-memory-mcp`:
`tools/recon_normalize.py` rewrites Hex-Rays pseudocode into valid C and stamps a header
comment — address, size, IDA callers/callees, referenced strings, and accumulated
annotations — that becomes the function's `docstring` and is BM25-indexed.
`tools/recon_vtables.py` walks MSVC RTTI into `vtables.tsv` and emits one C file per class,
so "who implements slot N of `GameScreen`" is a graph query rather than a hopeless sweep.
`recon/annotations/kdgame.jsonl` + `tools/recon_note.py` hold what agents have worked out,
in git, surviving `--rebuild`.

**Why normalization is not cosmetic.** Measured on a 300-function slice: raw pseudocode
yields **217/300** Function nodes — 28% vanish on `__usercall` / `@<eax>`, and among the
casualties is `sub_4ACDA0`, the gamma ramp. Two regexes bring it to **300/300**. The losses
concentrate in SSE/float code, i.e. exactly where this project has already been misled twice.

**What was CANCELLED from the original six-point plan, and why.** The from-scratch SQLite
schema (`functions/xrefs/vtables/fields/immediates/strings`) is dropped: the server already
provides the graph, BM25, full text, Cypher with recursive traversals and complexity metrics.
Forking the server is dropped: the 28% loss is fixed from OUTSIDE by two regexes, and a
vtable sidecar outside is cheaper than a private binary plus a permanent rebase on upstream.
The field / immediate / data-xref indices are deferred: in pseudocode those are
`*(_DWORD *)(a1 + 0xCC)`, `dword_6F3640` and plain literals, already covered by full-text
search. They stay cancelled until a measurement demands them.

**Honest limits.** The graph's call edges are recovered from pseudocode TEXT and do not match
IDA exactly (measured; see the plan's journal) — exact direct calls stay in each function's
header and in `recon_query.py callers`. RTTI does not cover every class, so vtable coverage
is partial and measured, never presented as complete. And the whole thing is a layer over ONE
unreviewed Hex-Rays pass: nothing from the graph becomes a fact without confirmation from
disassembly or from data.
```

- [ ] **Step 5: Проверить, что все тесты по-прежнему зелёные**

```bash
python3 -m unittest discover -s tools/tests -t . -v
```

Ожидается: `OK`.

- [ ] **Step 6: Коммит**

```bash
git add docs/04-recon-corpus.md CLAUDE.md HANDOFF.md
git commit -m "docs: graph index is the recon entry point; corpus and IDA are steps 2 and 3"
```

---

## Journal / Журнал замеров

Заполняется по ходу выполнения. Пустая строка означает, что шаг не выполнен, — не «получилось».

| замер | значение | задача |
|---|---|---|
| сборка дерева, 1000 функций | 6.7 с (холодный кэш), 4.2 с (повторно) | 5.5 |
| индексация 1000 функций, время | ≈12 с (wall clock, `mode='fast'`, верхняя оценка — включает round-trip MCP) | 5.6 |
| `Function` на срезе 1000 | **1000 / 1000** (до правки — 978; 22 потери сняты новыми регулярками) | 5.6 |
| сборка полного дерева, время | 40.5 с → 10041 файлов | 6.1 |
| индексация 10041, время | ≈15 с (wall clock, `mode='fast'`; 30163 нод, 64695 рёбер) | 6.2 |
| **`Function` на полном корпусе (критерий №1)** | **10041 / 10041 — критерий выполнен** (baseline без нормализации ≈7200) | 6.3 |
| рёбра `CALLS` в графе vs прямые вызовы IDA | 22492 vs 28044 = **80.2 %** | 6.5 |
| **шапка → `docstring` (`CONTAINS 'callers:'`)** | 0 → **10041 / 10041** (шапка = блочный комментарий) | 6.4 |
| `docstring CONTAINS 'UNANNOTATED'` | 3 → **10040** (= все, кроме одной аннотированной) | 6.4 |
| предел длины `docstring` | **≈500 символов**, обрезается с конца → знание вынесено в начало шапки | 6.4 |
| vftable с 0 слотов | **7 из 990** (0.7 %) — обе причины разобраны ниже | 7.4 |
| классов / слотов всего | **864 класса / 7496 слотов** (медиана 4 слота, максимум 60 — `TextBox` @ `0x688DF4`) | 7.4 |
| слотов у `GameScreen` (ожидание 43) | **43 — сходится с HANDOFF.md ровно**, метод подтверждён независимо | 7.3 |
| **запрос, отвечающий на «слот N класса X» (критерий №2)** | `search_code(pattern="vtable of GameScreen @", path_filter="_vtables/vtable_GameScreen\\.c$", mode="full", limit=1)` — **один запрос, все 43 слота с реализациями**. Графом (`query_graph` по рёбрам инициализатора) — **НЕ работает**, разбор ниже | 8.6 |
| `Function` после добавления 983 vtable-файлов | **10041** — без изменений (32129 нод, 62068 рёбер) | 8.5 |
| **запросов на вопрос о крышах, исход (критерий №3, №4)** | **6 из 15 разрешённых — НАЙДЕН**: `sub_570080` @ `0x570080`. Эталон для сравнения: три прошлых раунда без индекса, последний — 71 вызов и нулевой результат | 9.4 |

**Имя проекта в codebase-memory-mcp** (выводится сервером из пути, нужно для всех
`query_graph`): `Users-petrpopov-.cache-kdr-recon-kdgame-index_src`.
Срез на 1000 индексировался как `tmp-kdr_index_1000`.

### Что нашлось на шаге 5.6 (гейт «ровно 1000»)

Первая индексация среза дала **978/1000**. Ни один из ожидавшихся кандидатов
(`__PAIR__`, `MEMORY[`, `_UNKNOWN`) виноват не был — все 22 потери оказались **C++-именами,
протёкшими из Hex-Rays в ОБЪЯВЛЕНИЕ функции**:

```
std::exception * sub_402280(std::exception *this, int a2)
int _STL::basic_streambuf<char,_STL::char_traits<char>>::~basic_streambuf<char,...>()
```

`::` внутри ПАРАМЕТРА C-грамматика переживает (error recovery), `::` в типе возврата или
в имени функции — нет: определение перестаёт быть определением, и функция молча исчезает из
графа. Это ровно кадры STL/exception/Vis-обёрток, то есть то, куда приземляется трейс краша.
В `to_valid_c` добавлены три правила (+6 тестов): плоское переписывание квалифицированных и
шаблонных C++-имён, MSVC-имена в обратных кавычках (одиночный апостроф в `` `vftable' ``
открывает символьный литерал и съедает закрывающую скобку функции), сырые mangled-имена
`?…@…`. После правки — 1000/1000 и 10041/10041.

### Шаг 6.4 (шапка → `docstring`): сначала провал, затем починка

**Провал.** Ожидание «шапка становится `Function.docstring`» сначала **не выполнилось**.
Индексатор берёт БЛИЖАЙШИЙ комментарий перед определением, и у декомпилированных функций
это была собственная строка корпуса `// <name> @ <ea>`, стоявшая между шапкой и объявлением.
Замер: `f.docstring` у `sub_4ACDA0` = `// sub_4ACDA0 @ 0x4ACDA0` (без `KNOWN:`),
`CONTAINS 'callers:'` → **0**, `CONTAINS 'UNANNOTATED'` → **3** (ровно три провалившиеся
декомпиляции, у которых `render_failed_function` ставит определение сразу за шапкой).

**Что измерено про формы комментария** (три формы, проиндексированные отдельно):

* блочный `/* … */` из нескольких строк → в `docstring` попадает **целиком**;
* последовательность строк `// …` → **только ПОСЛЕДНЯЯ строка**;
* блок, а сразу за ним одна `// …` → **побеждает `//`-строка**, блок теряется.

**Починка (Task 4, переделан).** Шапка собирается ОДНИМ блочным комментарием (`_comment`),
`*/` из текста аннотаций экранируется как `* /`, а `render_function` снимает с тела ведущий
баннер и вносит ремарки Hex-Rays внутрь блока.

**Две ловушки, всплывшие только на полном корпусе:**

1. После снятия одного баннера `callers:` дало 9802/10041. Недостающие 239 — тела со ВТОРОЙ
   ведущей `//`-строкой (`// attributes: thunk`, `// local variable allocation has failed`).
   Одной такой строки хватает, чтобы выбросить всю шапку. Теперь снимаются ВСЕ ведущие
   `//`-строки, а содержательные переносятся внутрь блока.
2. `docstring` **обрезается на ~500 символах**. При `UNANNOTATED`/`KNOWN` в конце шапки
   маркер не доживал у **443 из 10041** функций. Знание переставлено в НАЧАЛО шапки, сразу
   за строкой идентичности.

**Итог после починки** (полный корпус, `mode='fast'`, 30163 ноды / 54654 ребра):

| запрос | было | стало |
|---|---|---|
| `MATCH (f:Function) RETURN count(f)` | 10041 | **10041** (без потерь) |
| `docstring CONTAINS 'callers:'` | 0 | **10041** |
| `docstring CONTAINS 'UNANNOTATED'` | 3 | **10040** (= 10041 − 1 аннотированная) |
| `docstring` у `sub_4ACDA0` | `// sub_4ACDA0 @ 0x4ACDA0` | шапка целиком, включая `KNOWN: gamma ramp builder` и весь текст аннотации |

Запрос «дай все функции со статусом understood» через `query_graph` по `docstring` теперь
работает. Тестов в `tools/tests`: 40, все зелёные.

### Шаг 7.3–7.4 (обход vtable): что именно измерено

Проход по IDA — **2.2 с** целиком (база переоткрылась за секунду, как и обещал
`db_open_seconds: 0.9`), 990 vftable → 7496 слотов.

`GameScreen` — **43 слота**, ровно как посчитано вручную в прошлой сессии
(`HANDOFF.md`, открытый вопрос №6). Совпадение независимое: там считали глазами в GUI,
здесь — эвристикой «читаем dword'ы, пока каждый указывает на НАЧАЛО функции и пока
адрес не получил собственное имя». Слоты 29 и 30 указывают на один и тот же
`sub_630B80`, слот 41 — `nullsub_2`; ни то ни другое обход не ломает.

**Арифметика классов.** 990 строк vftable в `rtti.tsv` — это 865 различных имён классов:
у 92 имён больше одной таблицы (множественное наследование даёт по vftable на базу),
что даёт 125 «лишних» таблиц. Классов, у которых восстановился хотя бы один слот, — 864.

**Все 7 пустых vftable объяснены, багом обхода не является ни одна:**

* `_STL::__Named_exception` @ `0x6818A8` — по этому адресу лежит не таблица указателей,
  а **массив RVA** (`0x002EF74C` и соседи — это `VA − image_base`, то есть ссылки на
  строки, а не на код). Это промах извлечения RTTI в `rtti.tsv`, 1 строка из 990, а не
  промах обхода: читать там нечего.
* 6 остальных (`VehicleDeadList` ×2, `RespawnerDeadList` ×2, `DeadListImp1<IsTraderCondition>`,
  `DeadListImp1<IsHeroCondition>`) — слот 0 у всех шести указывает **внутрь** одной и той же
  функции `sub_578CD0` (81 байт, адреса `0x578CD8`/`0x578CE0`/`0x578CE8`/`0x578CF0`/`0x578CF8`).
  Это классический MSVC: несколько крошечных однотипных методов слиты компоновщиком и
  склеены IDA в одну функцию, так что `f.start_ea != ptr` и обход честно останавливается.
  Лечится только правкой границ функций в базе; на 0.7 % покрытия не стоит.

### Шаг 8.6 (критерий №2): графом — нет, текстом — да, одним запросом

**Графовый путь провалился, и это надо назвать прямо.** 983 vtable-файла дают в индексе
**только ноды `File` и `Module`** и **ни одного ребра**:

```
MATCH (n) WHERE n.file_path STARTS WITH '_vtables/'
      AND NOT n:File AND NOT n:Module RETURN labels(n)[0], n.name   -> 0 строк
MATCH (v:Variable)-[r]->(f:Function) WHERE v.name = 'vtable_GameScreen'
      RETURN type(r), f.name                                        -> 0 строк
```

Индексатор не заводит ноду ни на `void *vtable_X[]`, ни на форвард-декларации
`void sub_Y(void);` — он извлекает только ОПРЕДЕЛЕНИЯ функций. Побочный (хороший) эффект:
983 новых файла **не изменили `Function` — как было 10041, так и осталось**, критерий №1
не размывается; выросли только `File`/`Module` (30163 → 32129 нод).

**Текстовый путь выполняет критерий буквально — один запрос, полный ответ:**

```
search_code(project="Users-petrpopov-.cache-kdr-recon-kdgame-index_src",
            pattern="vtable of GameScreen @",
            path_filter="_vtables/vtable_GameScreen\.c$",
            mode="full", limit=1)
```

→ `total_grep_matches: 1`, и в `source` весь файл: 43 строки вида
`sub_4654D0,   // slot 12 @ 0x4654D0`. Вопрос «кто реализует слот 12 класса `GameScreen`»
закрыт одним вызовом, без чтения файлов и без второго запроса.

**Обратное направление — то, ради чего всё и делалось** — тоже один запрос. Функция без
единого прямого вызывающего:

```
search_code(pattern="    sub_4654D0,", path_filter="^_vtables/", mode="compact", limit=10)
```

→ `_vtables/vtable_GameScreen.c`, строка 62 = слот 12. Раньше на этот вопрос статический
recon ответа не имел вообще: в `callgraph.tsv` у такой функции `callers: NONE`.

**Оговорка, чтобы не было иллюзий.** `path_filter` в этом запросе — не украшение, а
обязательная часть. Запрос из спеки (`pattern="vtable of GameScreen"`, `limit=1`) **даёт
неверный класс**: под шаблон подходят 19 файлов (все вложенные `GameScreen::*`), и первым
вернулся `GameScreen::VehicleMonitor`. Добавление `@` не помогает — `total_grep_matches`
остаётся 19, то есть pattern матчится не как литеральный grep по строке. Отбирает ровно
нужный класс только `path_filter` по имени файла. Отсюда и правка `write_vtable_files`:
имя файла обязано быть уникальным на таблицу (см. ниже).

**Дефект, найденный при реализации.** Код `write_vtable_files` из спеки именует файл только
по имени класса. На kdgame это молча теряет **125 таблиц из 990**: 92 имени класса владеют
несколькими vftable (множественное наследование = по таблице на базу), и вторая перезаписала
бы первую. Именно вторичные базы дают тот диспатч, который прямой граф вызовов видит хуже
всего. Файл теперь при коллизии получает суффикс-адрес (`vtable_X__0x685904.c`), сам массив
остаётся `vtable_X`, чтобы запрос не требовал знать адрес. Проверка: 990 − 7 пустых = **983
файла на диске**, ни одной потери. Тест `test_two_vtables_of_one_class_do_not_overwrite_each_other`.

### Task 9 (критерий №3): вопрос о крышах закрыт за 6 запросов из 15

**Исход: НАЙДЕН.** Обработчик клика HUD-виджета `"roof"` — `sub_570080` @ `0x570080`.
Диспетчер всех HUD-кнопок — `sub_4657B0` @ `0x4657B0` (слот 42 vftable `GameScreen`).
Обе аннотации записаны в `recon/annotations/kdgame.jsonl` со статусом `understood`.

**Все 6 запросов, по порядку** (чтения тел через `recon_query.py func` в бюджет не входят
по условию задачи):

1. `search_code(pattern="\"roof\"", limit=25)` → строка `"roof"` встречается **только** в
   конструкторе `sub_461C70`, 2 раза. Значит обработчик сравнивает УКАЗАТЕЛИ виджетов, а не
   имена — поиск по имени дальше бессмыслен. Отрицательный результат, но он сузил задачу.
2. `search_code(pattern="\\+ (196|200|204|208|212|216)\\)", regex=true, path_filter="^seg_004[6-7]")`
   → поле `+0xCC` не читается больше нигде в этом диапазоне. Второй полезный отрицательный
   ответ: доступ идёт не по константному смещению, а индексом по массиву.
3. `search_code(pattern="\\+ 136\\) = ", regex=true, path_filter="^seg_004[4-9]")` → сеттера
   контроллера в такой форме нет, только обнуление в конструкторе.
4. `search_code(pattern="(this|a1|result)\\[34\\] = |\\+ 34\\) = ", regex=true, path_filter="^seg_004[5-7]")`
   → `sub_466650` = `GameScreen::setController` (`*(this+34) = a2`, in_degree 5).
5. `search_code(pattern="GameScreenController", path_filter="^seg_")` → 4 попадания;
   `sub_55DE70` показывает раскладку множественного наследования `GameFormImp`:
   `+4 SpawnObserver`, `+8 EntityObserver`, `+12 GameScreenController`.
6. `search_code(pattern="    sub_570460,", path_filter="^_vtables/")` → **пусто**. Единственный
   запрос, не давший ничего: `sub_570460` в таблицах не сидит. Обратный vtable-поиск —
   не серебряная пуля, он отвечает только про виртуальные методы.

**Цепочка, каждое звено доказано** (сам разбор — в теле аннотации на `0x570080`):

`GameScreen::ctor sub_461C70` кэширует ПАРЫ виджетов с `+164`, шаг 8: пара 5 =
(`+0xCC "roof"`, `+0xD0 "roof"`) → базовый `Screen::onWidgetEvent sub_45CE40` по типу
виджета 3 уходит в слот 42 → `GameScreen::sub_4657B0` линейно ищет кликнутый указатель
среди 14 полей `*_hot` (`168..272`, шаг 8), получает индекс и зовёт
`controller->slot1(index)` → контроллер = подобъект `GameScreenController` внутри
`GameFormImp` по `+12`, его таблица — **четвёртая** vftable `GameFormImp` `0x693898`
(ровно 8 слотов, слот 0 — adjustor-thunk `0x5604DB`), слот 1 = `sub_56DEE0` →
`case 5: sub_570080()`.

**Решающая арифметика, связывающая индекс 5 с полями из HANDOFF:**
`sub_4649D0(this,a2)` читает `*(this + 2*a2 + 41)` = байт `164+8*a2`; при `a2=5` это
байт **204 = `0xCC`**. `sub_466610(this,a2,…)` читает `*(this + 2*a2 + 42)` = байт
`168+8*a2`; при `a2=5` это байт **208 = `0xD0`**. Оба — те самые виджеты `"roof"` из
конструктора. Плюс независимая перекрёстная проверка: весь `switch` в `sub_56DEE0`
ложится на порядок имён в конструкторе (0 run, 1 sit, 2 special, 3 use, 4 eyes, 5 roof,
6 journal, 7 endturn → `state=6`, 8 menu, 9 visibility, 10/11/12 autoshot/snapshot/aimshot,
13 backpack).

**Что осталось НЕ проверенным** (записано и в аннотации, чтобы не выдать это за полное
знание): `sub_570080` завершается вызовом `sub_522570(!state)`, который дёргает
`sub_403F60()` (глобал `dword_70BCDC`) → vslot 32 → объект → его vslot 76 (индекс 19) с
булевым флагом, и затем `sub_4AED30`/`sub_494800` для перерисовки. **Сам слот 19 не
разрезолвен**, так что «прячет крышу» против «прячет второй этаж» — вывод из ИМЕНИ
виджета, а не прочитанный из сеттера. Также не доказано, что `*(widget+80)==2` — именно
нажатие, и ничего не подтверждено динамически на живом оригинале.

**Чем именно помог новый индекс.** Развязку дал не обратный vtable-поиск (запрос 6 как раз
пустой), а сочетание: (а) регулярки по всему корпусу одним запросом с `path_filter` по
адресному диапазону — три первых запроса это ОТРИЦАТЕЛЬНЫЕ ответы, каждый из которых
отсекал целое направление, и раньше именно они стоили десятков вызовов; (б) `vtables.tsv`
как таблица — «у какого класса ровно 8 слотов и adjustor-thunk в слоте 0» превращает
абстрактный `GameScreenController` в конкретный `sub_56DEE0` за один взгляд. Прямой
граф вызовов на этом месте слеп полностью: у `sub_4657B0` `callers: NONE`.
