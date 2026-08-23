#!/usr/bin/env python3
"""R4a1: перевод обращений к телу с позиции в списке на номер сущности.

Одноразовый инструмент правки, удаляется тем же коммитом.
"""
import re
import sys

RECV = r"(?P<recv>[A-Za-z_][A-Za-z0-9_]*(?:\s*\.\s*[a-z_][A-Za-z0-9_]*)*?)\s*\.\s*population_placements"


def balanced(text, start, open_ch, close_ch):
    """Индекс закрывающей скобки для открывающей в позиции start."""
    depth = 0
    i = start
    while i < len(text):
        ch = text[i]
        if ch == open_ch:
            depth += 1
        elif ch == close_ch:
            depth -= 1
            if depth == 0:
                return i
        elif ch == '"':
            i += 1
            while i < len(text) and text[i] != '"':
                if text[i] == "\\":
                    i += 1
                i += 1
        i += 1
    raise SystemExit(f"не закрыта скобка с позиции {start}")


def rewrite(text, pattern, opener, closer, plain, muted):
    out = []
    pos = 0
    count = 0
    while True:
        m = pattern.search(text, pos)
        if m is None:
            break
        close = balanced(text, m.end() - 1, opener, closer)
        inner = text[m.end():close]
        out.append(text[pos:m.start()])
        door = muted if m.groupdict().get("amp") == "&mut " else plain
        out.append(f"{m.group('recv')}.{door}({inner})")
        pos = close + 1
        count += 1
    out.append(text[pos:])
    return "".join(out), count


def main(paths):
    for path in paths:
        with open(path, encoding="utf-8") as handle:
            text = handle.read()
        before = text
        text, n_index = rewrite(
            text,
            re.compile(r"(?P<amp>&mut |&)?" + RECV + r"\s*\["),
            "[", "]", "body", "body_mut",
        )
        text, n_getmut = rewrite(
            text,
            re.compile(RECV + r"\s*\.get_mut\("),
            "(", ")", "try_body_mut", "try_body_mut",
        )
        text, n_get = rewrite(
            text,
            re.compile(RECV + r"\s*\.get\("),
            "(", ")", "try_body", "try_body",
        )
        # `.iter().enumerate()` -- обход, который обязан идти по реестру.
        text, n_walk = re.subn(
            RECV + r"\s*\.iter\(\)\s*\.enumerate\(\)",
            lambda m: f"{m.group('recv')}.bodies()",
            text,
        )
        if text != before:
            with open(path, "w", encoding="utf-8") as handle:
                handle.write(text)
        print(f"{path}: [] {n_index}, get {n_get}, get_mut {n_getmut}, обход {n_walk}")


if __name__ == "__main__":
    main(sys.argv[1:])
