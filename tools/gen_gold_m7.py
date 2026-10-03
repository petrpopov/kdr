#!/usr/bin/env python3
"""Снять золотые таблицы арифметики M7, ИСПОЛНИВ код оригинала.

Две формулы, которые веха M7 внесла в порт и которые можно исполнить:

* `sub_584AF0` — выбор ЗОНЫ попадания по броску. Единственная случайность, которую тратит
  попавший выстрел.
* `sub_52E700` — процент точности в вероятность (`percent * 0.01f`). От неё зависит короткое
  замыкание «100% не крутит ГПСЧ» в `attack::hits`.

Выход — TSV в `crates/kdgame/oracle/gold/`, который читает
`crates/kdgame/tests/unit/oracle_m7_math.rs`.

    .venv-emu/bin/python tools/gen_gold_m7.py

⚠️ Пороги зон (`head_hit_prb`/`hands_hit_prb`/`legs_hit_prb`) НЕ выставляются здесь явно, в
отличие от констант `unit_inv.txt` в `gen_gold_m6.py`: шипнутый `Scripts/pol/unit_inv.txt` строк
`*_hit_prb` не содержит вовсе (проверено: ноль совпадений на 39 строках), поэтому в игре работают
ровно те значения, что лежат в `.data` образа. Их и исполняем.
"""

from __future__ import annotations

import struct
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

from emu_oracle import Emulator  # noqa: E402

GOLD_DIR = Path(__file__).resolve().parent.parent / "crates/kdgame/oracle/gold"


def _f32(value: float) -> float:
    return struct.unpack("<f", struct.pack("<f", value))[0]


def _hex32(value: float) -> str:
    return f"{struct.unpack('<I', struct.pack('<f', value))[0]:08x}"


def _next_up(value: float) -> float:
    """Следующее представимое single ВВЕРХ."""
    bits = struct.unpack("<I", struct.pack("<f", _f32(value)))[0]
    return struct.unpack("<f", struct.pack("<I", bits + 1))[0]


def _next_down(value: float) -> float:
    bits = struct.unpack("<I", struct.pack("<f", _f32(value)))[0]
    return struct.unpack("<f", struct.pack("<I", bits - 1))[0]


# -- sub_584AF0: код зоны попадания -----------------------------------------------------
#
# Функция начинается с `call sub_510BE0` (бросок ГПСЧ) и кладёт его в [ebp-4] через x87
# `fstp`. x87 харнесс не моделирует, да и композиция «ГПСЧ + сравнение» уже покрыта отдельно
# (`rng_real_draw.tsv` доказывает сам бросок). Поэтому входим СРАЗУ ПОСЛЕ `fstp`, положив
# бросок в [ebp-4] руками: дальше исполняется вся арифметика сравнений, как есть, включая
# чтение трёх порогов из `.data` и накопительные сложения в single.
#
# Стоп -- на паддинге за концом функции: у неё ТРИ выхода `ret 4`, и все три приземляются на
# него через ловушку возврата харнесса.
ZONE_START = 0x584AFC
ZONE_STOP = 0x584B56
#: `[ebp-4]`, куда `fstp` положил бы бросок. Функция запущена ПОСЛЕ своего пролога,
#: поэтому `ebp` -- кадр харнесса, и адрес считает `local_of_given_frame`.
ZONE_ROLL_LOCAL = 4


def zone_rows(emu: Emulator) -> list[tuple[str, ...]]:
    """Точки сетки — обе стороны КАЖДОЙ границы, плюс концы замкнутого диапазона броска.

    Границы считаются в single ровно так же, как их считает функция: `t1`, `t1+t2`,
    `(t1+t2)+t3`. Их численные значения здесь НЕ выписываются — они читаются из образа
    исполнением, а сетка строится вокруг того, что получилось.
    """
    t1 = _f32(0.1)
    t12 = _f32(t1 + _f32(0.2))
    t123 = _f32(t12 + _f32(0.3))

    rolls: list[float] = []
    for bound in (t1, t12, t123):
        rolls.extend([_next_down(bound), bound, _next_up(bound)])
    # Концы диапазона, который `sub_510BE0` реально выдаёт, и несколько точек внутри полос.
    rolls.extend([0.0, _next_up(0.0), 0.05, 0.2, 0.45, 0.8, _next_down(1.0), 1.0])
    rolls = sorted(set(_f32(value) for value in rolls))

    rows = []
    for roll in rolls:
        emu.set_f32(Emulator.local_of_given_frame(ZONE_ROLL_LOCAL), roll)
        code = emu.run(
            start=ZONE_START,
            stop=ZONE_STOP,
            stack=[0],  # единственный аргумент; функция его не читает, но снимает `ret 4`
            ret="eax",
        )
        rows.append((_hex32(roll), str(code)))
    return rows


# -- sub_52E700: процент -> вероятность -------------------------------------------------
#
# `movd xmm0, [ebp+0xC]` -> `cvtdq2ps` -> `mulss [0x6822EC]`. Первый аргумент функция не
# читает вовсе. Входим ПОСЛЕ пролога и останавливаемся перед `fld`: к этому моменту результат
# уже лежит и в xmm0, и в [ebp+0xC]; берём его из xmm0.
PROBABILITY_START = 0x52E703
PROBABILITY_STOP = 0x52E718


def probability_rows(emu: Emulator) -> list[tuple[str, ...]]:
    percents = list(range(0, 101))
    # За границами того, что отдаёт зажатая формула точности: если зажим когда-нибудь снимут,
    # таблица уже скажет, что оригинал считает на этих входах.
    percents.extend([-100, -1, 101, 1000])
    rows = []
    for percent in sorted(set(percents)):
        value = emu.run(
            start=PROBABILITY_START,
            stop=PROBABILITY_STOP,
            stack=[0, percent],
            ret="xmm0_f32",
        )
        rows.append((str(percent), _hex32(value)))
    return rows


TABLES = [
    ("hit_zone_of_roll.tsv", ("roll_f32", "zone_code"), zone_rows),
    ("hit_probability.tsv", ("accuracy_percent", "probability_f32"), probability_rows),
]


def main() -> int:
    GOLD_DIR.mkdir(parents=True, exist_ok=True)
    for filename, header, produce in TABLES:
        emu = Emulator()
        rows = produce(emu)
        path = GOLD_DIR / filename
        with path.open("w", encoding="utf-8") as handle:
            handle.write(
                "# снято ИСПОЛНЕНИЕМ байтов kdgame.exe -- tools/gen_gold_m7.py\n"
            )
            handle.write("\t".join(header) + "\n")
            for row in rows:
                handle.write("\t".join(row) + "\n")
        print(f"{path.name}: {len(rows)} строк")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
