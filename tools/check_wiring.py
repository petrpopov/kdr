#!/usr/bin/env python3
"""Gate: a `logic/` module the running game never reaches must be declared.

WHY THIS EXISTS
---------------
The 2026-08-08 audit found five `logic/` modules -- 1470 lines, recovered from
the original, proven against golden tables taken by executing the original's own
bytes, covered by unit tests -- that the game calls exactly zero times. No gate
saw it, and no gate could: unit tests feed a formula its inputs directly, and the
oracle diffs a formula against a formula. Both are green while the module is
dead code.

This tool is the missing gate. It fails when a `logic/` module is unreachable
from non-test code outside `logic/` AND is not listed, with a reason and a date,
in `crates/kdgame/oracle/UNWIRED_WAIVERS.md`. A waiver does not fix anything; it
makes the debt visible and dated, which is the whole point -- a green gate bought
by hiding the finding would be worse than a red one.

LIMIT, STATED UP FRONT
----------------------
Reachability is measured TEXTUALLY: does any non-test, comment-stripped file
outside the module name it. It is blind to dispatch through a trait object.
So a module this tool calls reachable is NOT proven to run in the game -- only a
module it calls unreachable is proven not to. `wired: true` proves nothing.

Usage:
  python3 tools/check_wiring.py            # exit 1 if an undeclared module is dead
  python3 tools/check_wiring.py --list     # print the state, always exit 0
"""
import argparse
import datetime
import os
import re
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from portmap_gen import REPO, logic_reachability   # noqa: E402

WAIVERS = "crates/kdgame/oracle/UNWIRED_WAIVERS.md"
STALE_DAYS = 90
_ROW = re.compile(r"^\|\s*`?(?P<mod>[\w]+)`?\s*\|\s*(?P<date>\d{4}-\d{2}-\d{2})\s*\|"
                  r"\s*(?P<why>[^|]*?)\s*\|\s*$")


def _label(repo, crate, mod):
    """`logic/foo.rs` or `logic/foo/` -- a module may be a file or a directory."""
    d = os.path.join(repo, "crates", crate, "src", "logic", mod)
    return f"logic/{mod}/" if os.path.isdir(d) else f"logic/{mod}.rs"


def read_waivers(path):
    """{module: (date, reason)} from the markdown table; malformed rows reported."""
    out, bad = {}, []
    if not os.path.exists(path):
        return out, bad
    for n, line in enumerate(open(path, encoding="utf-8"), 1):
        line = line.rstrip("\n")
        if not line.startswith("|"):
            continue
        if re.match(r"^\|[\s:-]+\|", line) or "модуль" in line or "module" in line:
            continue
        m = _ROW.match(line)
        if m:
            why = m.group("why").strip()
            if why:
                out[m.group("mod")] = (m.group("date"), why)
            else:
                bad.append((n, line, "пустая причина"))
        else:
            bad.append((n, line, "не разобрана: ожидается `| модуль | ГГГГ-ММ-ДД | причина |`"))
    return out, bad


def main():
    ap = argparse.ArgumentParser(
        description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--repo", default=REPO)
    ap.add_argument("--crate", default="kdgame")
    ap.add_argument("--list", action="store_true",
                    help="print the state and always exit 0")
    args = ap.parse_args()

    reachable, unwired = logic_reachability(args.repo, args.crate)
    waiver_path = os.path.join(args.repo, WAIVERS)
    waivers, malformed = read_waivers(waiver_path)
    today = datetime.date.today()

    dead = {m: n for m, n in unwired}
    undeclared = sorted((m for m in dead if m not in waivers),
                        key=lambda m: -dead[m])
    declared = sorted((m for m in dead if m in waivers), key=lambda m: -dead[m])
    stale = sorted(m for m in waivers if m not in dead)

    print("check_wiring: достижимость модулей logic/ из работающей игры")
    print(f"  модулей logic/:   {len(reachable) + len(dead)}")
    print(f"  достижимо:        {len(reachable)}")
    print(f"  НЕ достижимо:     {len(dead)}")
    print(f"  отсрочек в файле: {len(waivers)}  ({WAIVERS})")
    print()

    if declared:
        print("НЕ ПОДКЛЮЧЕНО, отсрочка есть:")
        for m in declared:
            date, why = waivers[m]
            try:
                age = (today - datetime.date.fromisoformat(date)).days
                age_s = f"{age} дн."
                if age > STALE_DAYS:
                    age_s += f" -- СТАРШЕ {STALE_DAYS} ДНЕЙ, это уже не отсрочка"
            except ValueError:
                age_s = "дата не разобрана"
            print(f"  {_label(args.repo, args.crate, m)} ({dead[m]} строк) -- {date} ({age_s}): {why}")
        print()

    if stale:
        print("ПРОТУХШИЕ ОТСРОЧКИ (модуль подключён, строку надо удалить):")
        for m in stale:
            print(f"  {m} -- {waivers[m][1]}")
        print()

    if malformed:
        print("СТРОКИ ФАЙЛА ОТСРОЧЕК, КОТОРЫЕ НЕ РАЗОБРАНЫ:")
        for n, line, why in malformed:
            print(f"  {WAIVERS}:{n}: {why}")
            print(f"    {line}")
        print()

    if undeclared:
        print("ПРОВАЛ: модуль logic/ не вызывается из игры и не внесён в файл отсрочек.")
        for m in undeclared:
            print(f"  {_label(args.repo, args.crate, m)} -- {dead[m]} строк, вызывающих нет")
        print()
        print("Модуль не готов, пока он не подключён -- см. docs/06-spec-driven-porting.md.")
        print(f"Либо проведите вызов из рантайма, либо внесите строку в {WAIVERS}")
        print("с ПРИЧИНОЙ и датой. Вторая дорога ничего не чинит, она делает долг видимым.")
    else:
        print("OK: каждый недостижимый модуль logic/ объявлен с причиной и датой.")

    print()
    print("Оговорка: достижимость меряется текстом и слепа к диспетчеризации через")
    print("трейт-объект. Модуль, названный здесь достижимым, НЕ доказан работающим;")
    print("доказан только обратный случай. Проверка функций внутри живых модулей --")
    print("поле unwired_reason в crates/kdgame/oracle/portmap.generated.json.")

    if args.list:
        return 0
    return 1 if (undeclared or malformed) else 0


if __name__ == "__main__":
    sys.exit(main())
