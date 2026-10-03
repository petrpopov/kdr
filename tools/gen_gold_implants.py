#!/usr/bin/env python3
"""Снять золотую таблицу СУММЫ РЕЗИСТА, ИСПОЛНИВ код оригинала.

Три геттера резиста -- каждый складывает ДВА поля тела: базу из `people.txt` и бонус
снаряжения. Без второго слагаемого формула урона получает вход неверной ФОРМЫ: у
`super::damage::resisted` зажима нет, и за `100` множитель уходит в минус -- урон начинает
лечить (`motty`: `100 + 90 = 190` -> `-0.90`).

    sub_5166E0  shock     eax = [ecx+0x5c] + [ecx+0x3c]
    sub_516480  flame     eax = [ecx+0x60] + [ecx+0x40]
    sub_516410  electric  eax = [ecx+0x64] + [ecx+0x44]

Все три -- по три инструкции, `__thiscall`, без пролога, без вызовов, без глобалов
(дизассемблер, `tools/pe_disasm.py`). Эмулировать их можно целиком: `ecx` указывает на
поддельное тело в SCRATCH, поля выставляются руками, ответ читается из `eax`.

Что таблица доказывает:

* сложение -- ОБЫЧНОЕ 32-битное со знаком, БЕЗ зажима сверху и снизу (иначе строки за `100`
  и отрицательные не совпали бы);
* ни один из трёх геттеров не насыщает и не обрезает -- отдельная таблица `*_wrap.tsv`
  снимает поведение на переполнении `i32`, где оригинал молча заворачивает.

Выход -- TSV в `crates/kdgame/oracle/gold/`, дифф -- `crates/kdgame/tests/unit/oracle_m6_implants.rs`.

    .venv-emu/bin/python tools/gen_gold_implants.py
"""

from __future__ import annotations

import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

from emu_oracle import SCRATCH_BASE, Emulator  # noqa: E402

GOLD_DIR = Path(__file__).resolve().parent.parent / "crates/kdgame/oracle/gold"

#: Поддельное тело: только два поля на каждый вкус, всё остальное -- нули.
BODY = SCRATCH_BASE + 0x100

#: `(имя, адрес входа, адрес выхода, смещение базы, смещение бонуса)`.
#: Выход -- `ret` каждой из трёх функций; на нём же стоит ловушка возврата харнесса.
GETTERS = [
    ("shock", 0x5166E0, 0x5166E6, 0x3C, 0x5C),
    ("flame", 0x516480, 0x516486, 0x40, 0x60),
    ("electric", 0x516410, 0x516416, 0x44, 0x64),
]

#: База: `people.txt` даёт `0..100` на всех 166 строках (измерено), берём концы, середину и
#: обе стороны верхней границы.
BASES = [-10, 0, 1, 25, 50, 75, 99, 100]

#: Бонус: три шипнутых импланта дают `45`, `45` и `90` (`equipment.txt`), остальное -- ноль,
#: отрицательное и заведомо избыточное, чтобы область ЗА `100` была накрыта с запасом.
BONUSES = [-100, -45, -1, 0, 45, 90, 100, 200]


def sum_rows(emu: Emulator) -> list[tuple[str, ...]]:
    rows: list[tuple[str, ...]] = []
    for flavour, start, stop, base_offset, bonus_offset in GETTERS:
        for base in BASES:
            for bonus in BONUSES:
                emu.set_i32(BODY + base_offset, base)
                emu.set_i32(BODY + bonus_offset, bonus)
                total = emu.run(
                    start=start,
                    stop=stop,
                    regs={"ecx": BODY},
                    own_prologue=True,
                    ret="eax",
                )
                rows.append((flavour, str(base), str(bonus), str(total)))
    return rows


#: Точки, где сумма выходит за `i32`. В оригинале `add` молча заворачивает; отдельная таблица,
#: потому что порт на этих входах ведёт себя иначе (см. тест) и смешивать это с рабочим
#: диапазоном нельзя.
WRAP_POINTS = [
    (2_147_483_647, 1),
    (2_147_483_647, 2_147_483_647),
    (-2_147_483_648, -1),
    (-2_147_483_648, -2_147_483_648),
    (2_000_000_000, 2_000_000_000),
]


def wrap_rows(emu: Emulator) -> list[tuple[str, ...]]:
    rows: list[tuple[str, ...]] = []
    flavour, start, stop, base_offset, bonus_offset = GETTERS[0]
    for base, bonus in WRAP_POINTS:
        emu.set_i32(BODY + base_offset, base)
        emu.set_i32(BODY + bonus_offset, bonus)
        total = emu.run(
            start=start,
            stop=stop,
            regs={"ecx": BODY},
            own_prologue=True,
            ret="eax",
        )
        rows.append((flavour, str(base), str(bonus), str(total)))
    return rows


TABLES = [
    (
        "implant_resistance_sum.tsv",
        ("flavour", "base", "bonus", "total"),
        sum_rows,
    ),
    (
        "implant_resistance_wrap.tsv",
        ("flavour", "base", "bonus", "total"),
        wrap_rows,
    ),
]


def main() -> int:
    GOLD_DIR.mkdir(parents=True, exist_ok=True)
    for filename, header, produce in TABLES:
        emu = Emulator()
        rows = produce(emu)
        path = GOLD_DIR / filename
        with path.open("w", encoding="utf-8") as handle:
            handle.write(
                "# снято ИСПОЛНЕНИЕМ байтов kdgame.exe -- tools/gen_gold_implants.py\n"
            )
            handle.write("\t".join(header) + "\n")
            for row in rows:
                handle.write("\t".join(row) + "\n")
        print(f"{path.name}: {len(rows)} строк")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
