#!/usr/bin/env python3
"""Проверка слоёв крейта kdgame: зависимости кода идут только вниз.

Слои (снизу вверх): core -> data -> model -> logic -> level (без scene) -> level::scene и shell.
Нижний слой не имеет права называть верхний: `crate::level::...` из logic, `crate::shell::...`
из level и т.п. Ссылки в комментариях и строках не считаются (strip_comments из portmap_gen);
`pub use` старого пути в верхнем слое -- обычная нисходящая ссылка и нарушением не является.

Разрешено:
  core  -> (ничего)           data  -> core
  model -> core, data         logic -> core, data, model
  level (кроме scene) -> core, data, model, logic, level (кроме scene)
  level::scene, shell -> любой слой

Использование: python3 tools/check_layers.py   (exit 0 -- нарушений нет)
"""
import os
import re
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import portmap_gen as pg  # noqa: E402

SRC = os.path.join(pg.REPO, "crates", "kdgame", "src")
ALLOWED = {
    "core": {"core"},
    "data": {"core", "data"},
    "model": {"core", "data", "model"},
    "logic": {"core", "data", "model", "logic"},
    "level": {"core", "data", "model", "logic", "level"},
    "scene": {"core", "data", "model", "logic", "level", "scene", "shell"},
    "shell": {"core", "data", "model", "logic", "level", "scene", "shell"},
}
TOP = {"core", "data", "model", "logic", "level", "shell"}


def file_module(path):
    rel = os.path.relpath(path, SRC)[:-3].split(os.sep)
    if rel[-1] == "mod":
        rel = rel[:-1]
    return rel  # components of the module the file declares


def layer_of(comps):
    if not comps or comps[0] not in TOP:
        return None
    if comps[0] == "level" and len(comps) > 1 and comps[1] == "scene":
        return "scene"
    return comps[0]


def layer_of_target(comps):
    return layer_of(comps)


CRATE = re.compile(r"\bcrate::(\w+)(?:::(\w+))?")
CRATE_GROUP = re.compile(r"\bcrate::\{([^}]*)\}")
SUPER = re.compile(r"\b((?:super::)+)(\w+)")


def refs(comps, is_mod_file, text):
    """Yield (lineno, target components prefix) for each path that leaves the file's module."""
    for no, line in enumerate(text.split("\n"), 1):
        for m in CRATE.finditer(line):
            yield no, [m.group(1)] + ([m.group(2)] if m.group(2) else [])
        for m in CRATE_GROUP.finditer(line):
            for part in m.group(1).split(","):
                part = part.strip().split("::")
                if part and part[0]:
                    yield no, part[:2]
        for m in SUPER.finditer(line):
            n = m.group(1).count("super::")
            here = comps if is_mod_file else comps[:-1]
            base = here[: len(here) - (n - 1)] if n - 1 <= len(here) else []
            yield no, base + [m.group(2)]


def main():
    bad = []
    for path in pg.rust_files(SRC):
        comps = file_module(path)
        src_layer = layer_of(comps)
        if src_layer is None:
            continue
        is_mod = os.path.basename(path) == "mod.rs"
        # проверяем ВЕСЬ код файла, включая #[cfg(test)]: тест нижнего слоя тоже не лезет вверх
        with open(path, encoding="utf-8", errors="replace") as fh:
            text = pg.strip_comments(fh.read())
        for no, tgt in refs(comps, is_mod, text):
            dst = layer_of(tgt)
            if dst is None:
                continue
            if dst not in ALLOWED[src_layer]:
                bad.append((os.path.relpath(path, pg.REPO), no, src_layer, dst, "::".join(tgt)))
    for f, no, a, b, t in bad:
        print(f"{f}:{no}: {a} -> {b} ({t})")
    print(f"check_layers: нарушений {len(bad)}")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
