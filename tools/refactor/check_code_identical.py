#!/usr/bin/env python3
"""Проверка этапа 1: между HEAD и рабочим деревом код (всё, кроме `//`-комментариев)
побайтно одинаков, а каждая добавленная/удалённая строка в `git diff -U0` --
строка комментария или код с изменённым хвостовым комментарием.

Запуск:  python3 tools/refactor/check_code_identical.py [git-ревизия, по умолчанию HEAD]
"""
import os
import subprocess
import sys

sys.path.insert(0, os.path.dirname(__file__))
from strip_task_refs import strip_comments  # noqa: E402


def git(*a):
    return subprocess.run(["git", *a], capture_output=True, check=True).stdout


def main():
    rev = sys.argv[1] if len(sys.argv) > 1 else "HEAD"
    files = git("diff", "--name-only", rev, "--", "crates").decode().split()
    bad = 0
    for p in files:
        if not p.endswith(".rs"):
            print("не .rs в диффе:", p)
            bad += 1
            continue
        old = git("show", "%s:%s" % (rev, p)).decode("utf-8")
        with open(p, encoding="utf-8", newline="") as f:
            new = f.read()
        if strip_comments(old) != strip_comments(new):
            print("КОД ИЗМЕНЁН:", p)
            bad += 1
    nrem = nadd = ncode = 0
    for l in git("diff", "-U0", rev, "--", "crates").decode().split("\n"):
        if l.startswith(("+++", "---")) or not l[:1] in "+-" or not l:
            continue
        body = l[1:]
        if l[0] == "-":
            nrem += 1
        else:
            nadd += 1
        if not body.strip() or body.lstrip().startswith("//"):
            continue
        if "//" not in body:
            print("не комментарий:", l[:160])
            bad += 1
        else:
            ncode += 1
    print("файлов: %d, удалено строк: %d, добавлено: %d, из них строк с кодом и хвостовым комментарием: %d, ошибок: %d"
          % (len(files), nrem, nadd, ncode, bad))
    sys.exit(1 if bad else 0)


if __name__ == "__main__":
    main()
