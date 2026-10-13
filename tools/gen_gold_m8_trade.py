#!/usr/bin/env python3
"""Снять золотые таблицы арифметики ТОРГОВЛИ (M8, блок 7), ИСПОЛНИВ код оригинала.

Три куска чистой SSE-арифметики без единого `call` — ровно тот класс, ради которого эмулятор
заводился (см. `crates/kdgame/oracle/EMULATOR-ORACLE.md`):

* **G1 `0x537A20..0x537A47`** — `AmmoThing::GetCost` ЦЕЛИКОМ. `ecx` = поддельный `Thing`:
  `[ecx+0x10]` -> поддельный `ThingInfo`, `[ecx+0x18]` = count; `[info+0x18]` = basic_cost,
  `[info+0x78]` = basic_quality. Результат в `eax`.
* **G2 `0x57D4BF..0x57D4D3`** (попадание в map) и **`0x57D4D9..0x57D4E8`** (промах) — хвост
  `sub_57D490`, цена ПОКУПКИ игроком. Вход ставится ПОСЛЕ `call [eax+0x10]`: `eax` = базовая цена,
  `esi` = поддельный узел map, `[esi+0x20]` = множитель.
* **G3 `0x57D44F..0x57D463`** (попадание) и **`0x57D469..0x57D480`** (промах) — хвост
  `sub_57D420`, цена ПРОДАЖИ игроком, `[esi+0x1c]`. Вторая точка входа множителя не берёт вовсе,
  а читает `.data` по `0x684B14` — это ДОКАЗЫВАЕТ константу `0.7f` ИСПОЛНЕНИЕМ, а не чтением.

⚠️ Границы диапазонов сверены дизассемблером
(`python3 tools/pe_disasm.py "$KDR_RECON_DIR"/kdgame/bin/kdgame.exe 0x57D420 0x57D4F0`), а не
псевдокодом: заглушка/вход, поставленные на соседний адрес, дают ПРАВДОПОДОБНУЮ и неверную
таблицу.

Сетки входов берутся из ШИПНУТЫХ данных: все 61 пара `(basic_cost, basic_quality)` из
`ammunition.txt` и все различные поля 1/2 ячеек `traders.txt`. Путь к игре — `$KDR_GAME_DIR`
(умолчание то же, что у `crates/kdgame/src/shell/assets.rs`).

    .venv-emu/bin/python tools/gen_gold_m8_trade.py

Выход — TSV в `crates/kdgame/oracle/gold/`, который читает
`crates/kdgame/tests/unit/oracle_m8_trade.rs`. Значения `f32` — ШЕСТНАДЦАТЕРИЧНЫМ битовым узором:
эпсилон спрятал бы ровно ту ошибку (трункация против округления), ради которой всё и делается.
"""

from __future__ import annotations

import struct
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

from emu_oracle import SCRATCH_BASE, Emulator  # noqa: E402

GOLD_DIR = Path(__file__).resolve().parent.parent / "crates/kdgame/oracle/gold"

from kdr_env import env_value  # noqa: E402

# `$KDR_GAME_DIR` (окружение или ../.cargo/config.toml); не задан — пустой путь, main() скажет.
GAME_DIR = Path(env_value("KDR_GAME_DIR") or "")
LOGIC_DIR = GAME_DIR / "Data_unpacked/kdr_scripts/Scripts/Logic"

#: `sub_57D420`'s fallback multiplier, in `.data`. Сверяется, а не выставляется.
DEFAULT_SELL_FACTOR_VA = 0x684B14

# -- раскладка поддельных объектов в SCRATCH --------------------------------------------
THING = SCRATCH_BASE
INFO = SCRATCH_BASE + 0x100
NODE = SCRATCH_BASE + 0x200


def _hex32(value: float) -> str:
    return f"{struct.unpack('<I', struct.pack('<f', value))[0]:08x}"


def _read_table(path: Path) -> tuple[list[str], list[list[str]]]:
    """Шипнутый TSV в CP1251. Записи кончаются CRLF -- см. logic/table.rs."""
    text = path.read_bytes().decode("cp1251")
    rows = [line.split("\t") for line in text.split("\r\n") if line.strip()]
    return rows[0], rows[1:]


# -- G1: AmmoThing::GetCost -------------------------------------------------------------
#
# 0x537A20  mov eax,[ecx+0x10]      ; ThingInfo*
# 0x537A23  movd xmm0,[ecx+0x18]    ; count
# 0x537A28  movd xmm1,[eax+0x18]    ; basic_cost
# 0x537A2D  cvtdq2ps xmm0,xmm0
# 0x537A30  cvtdq2ps xmm1,xmm1
# 0x537A33  mulss xmm1,xmm0
# 0x537A37  movd xmm0,[eax+0x78]    ; basic_quality
# 0x537A3C  cvtdq2ps xmm0,xmm0
# 0x537A3F  divss xmm1,xmm0
# 0x537A43  cvttss2si eax,xmm1
# 0x537A47  ret                     <- стоп: результат уже в eax
AMMO_START = 0x537A20
AMMO_STOP = 0x537A47

#: Отсчёты, на которых видно и деление, и трункацию: пустая пачка, единица (у которой
#: `trunc(25*1/30)` даёт НОЛЬ и цену спасает только зажим `max(p,1)`), половина, ровно ёмкость,
#: на единицу больше ёмкости и все шипнутые ёмкости пачек.
AMMO_COUNTS = [0, 1, 2, 3, 7, 15, 29, 30, 31, 40, 64, 80, 99, 100, 128]


def ammo_pairs() -> list[tuple[int, int]]:
    """Все различные `(basic_cost, basic_quality)` из шипнутого `ammunition.txt`."""
    header, rows = _read_table(LOGIC_DIR / "ammunition.txt")
    cost_at = header.index("basic_cost")
    quality_at = header.index("basic_quality")
    pairs = {(int(row[cost_at]), int(row[quality_at])) for row in rows if row[0].strip()}
    return sorted(pairs)


def ammo_rows(emu: Emulator) -> list[tuple[str, ...]]:
    """Шипнутые пары × сетка отсчётов, плюс синтетика на деление на ноль и переполнение.

    Деление на ноль даёт бесконечность, а `cvttss2si` от неё — «целую неопределённость»
    `0x80000000`; насыщающий `as` в Rust дал бы `i32::MAX`, то есть ДРУГУЮ функцию. Шипнутые
    ёмкости все ненулевые, так что достижимо это только оверлеем данных — таблица держит его
    именно поэтому.
    """
    pairs = ammo_pairs()
    grid = [(cost, count, quality) for cost, quality in pairs for count in AMMO_COUNTS]
    grid += [
        (25, 1, 0),  # деление на ноль
        (25, 0, 0),  # 0/0 = NaN
        (0, 100, 30),
        (2_000_000_000, 2, 1),  # произведение вылетает за i32 ещё во float
        (25, -5, 30),  # отрицательный отсчёт: трункация К НУЛЮ, не вниз
    ]

    rows = []
    for cost, count, quality in grid:
        emu.set_i32(THING + 0x10, INFO)
        emu.set_i32(THING + 0x18, count)
        emu.set_i32(INFO + 0x18, cost)
        emu.set_i32(INFO + 0x78, quality)
        value = emu.run(
            start=AMMO_START, stop=AMMO_STOP, regs={"ecx": THING}, ret="eax"
        )
        rows.append((str(cost), str(count), str(quality), str(value)))
    return rows


# -- G2/G3: множители цены --------------------------------------------------------------
#
# Обе функции одинаковы до инструкции умножения. Вход — СРАЗУ ПОСЛЕ `call [eax+0x10]`, то есть
# `eax` уже держит базовую цену, которую вернул бы `Thing::GetCost()`.
#
# покупка, попадание:  0x57D4BF movd / cvtdq2ps / pop edi / mulss [esi+0x20] / pop esi / pop ebx
#                              / cvttss2si / pop ebp   -> стоп на 0x57D4D3 (`ret 8`)
# покупка, промах:     0x57D4D9 movd / cvtdq2ps / pop edi / pop esi / cvttss2si / pop ebx
#                              / pop ebp               -> стоп на 0x57D4E8   (умножения НЕТ)
# продажа, попадание:  0x57D44F ... mulss [esi+0x1c]   -> стоп на 0x57D463
# продажа, промах:     0x57D469 ... mulss [0x684B14]   -> стоп на 0x57D480
BUY_HIT = (0x57D4BF, 0x57D4D3)
BUY_MISS = (0x57D4D9, 0x57D4E8)
SELL_HIT = (0x57D44F, 0x57D463)
SELL_MISS = (0x57D469, 0x57D480)

#: Смещение множителя в узле map: покупка `+0x20`, продажа `+0x1c`.
BUY_FIELD = 0x20
SELL_FIELD = 0x1C

#: Базовые цены. Шипнутый разброс (`du` 450, `standart_shell` 25, `rapid_army_shell` 890,
#: `mark8` 8000) плюс края: ноль, единица, отрицательная цена (её даёт `AmmoThing::GetCost` на
#: отрицательном отсчёте) и `2^24 ± 1` — там, где переход через `f32` перестаёт быть
#: тождественным, что важно ИМЕННО для ветки промаха покупки, где умножения нет вовсе.
BASE_PRICES = [
    0,
    1,
    2,
    3,
    25,
    100,
    450,
    890,
    8000,
    32767,
    -1,
    -450,
    16_777_215,
    16_777_216,
    16_777_217,
    2_147_483_647,
]


def cell_fields() -> tuple[list[float], list[float]]:
    """Все различные поля 1 и 2 ячеек шипнутого `traders.txt`.

    Разведка перечислила девять значений поля 1; в шипнутом файле их 21. Сетка строится по
    файлу, а не по отчёту.
    """
    _, rows = _read_table(LOGIC_DIR / "traders.txt")
    first: set[float] = set()
    second: set[float] = set()
    for row in rows:
        for cell in row[1:]:
            cell = cell.strip().strip('"')
            if not cell or cell == "0":
                continue
            parts = cell.split(";")
            if len(parts) < 2:
                continue
            try:
                first.add(float(parts[0]))
                second.add(float(parts[1]))
            except ValueError:
                continue
    return sorted(first), sorted(second)


def _factor_rows(
    emu: Emulator,
    hit: tuple[int, int],
    miss: tuple[int, int],
    field: int,
    factors: list[float],
) -> list[tuple[str, ...]]:
    """Строка на каждую пару (база, множитель), плюс по строке на ветку промаха.

    Ветка промаха помечена в колонке множителя литералом `miss`: у покупки там НЕТ инструкции
    умножения вовсе, у продажи там `mulss` по `.data`. Порт обязан отличать эти два случая, и
    таблица заставляет его это делать.
    """
    rows = []
    for base in BASE_PRICES:
        for factor in factors:
            emu.set_f32(NODE + field, factor)
            value = emu.run(
                start=hit[0], stop=hit[1], regs={"eax": base, "esi": NODE}, ret="eax"
            )
            rows.append((str(base), _hex32(factor), str(value)))
        value = emu.run(
            start=miss[0], stop=miss[1], regs={"eax": base, "esi": NODE}, ret="eax"
        )
        rows.append((str(base), "miss", str(value)))
    return rows


def buy_rows(emu: Emulator) -> list[tuple[str, ...]]:
    first, _ = cell_fields()
    return _factor_rows(emu, BUY_HIT, BUY_MISS, BUY_FIELD, first)


def sell_rows(emu: Emulator) -> list[tuple[str, ...]]:
    _, second = cell_fields()
    return _factor_rows(emu, SELL_HIT, SELL_MISS, SELL_FIELD, second)


TABLES = [
    (
        "ammo_cost.tsv",
        ("basic_cost", "count", "basic_quality", "cost"),
        ammo_rows,
    ),
    ("trade_buy_factor.tsv", ("base", "factor_f32", "price"), buy_rows),
    ("trade_sell_factor.tsv", ("base", "factor_f32", "price"), sell_rows),
]


def main() -> int:
    emu = Emulator()
    fallback = emu.get_f32(DEFAULT_SELL_FACTOR_VA)
    if _hex32(fallback) != "3f333333":
        print(
            f"образ не тот: [{DEFAULT_SELL_FACTOR_VA:#x}] = {fallback!r} "
            f"({_hex32(fallback)}), ожидалось 0.7f (3f333333)",
            file=sys.stderr,
        )
        return 1
    print(f"  [{DEFAULT_SELL_FACTOR_VA:#x}] = {fallback!r}  ({_hex32(fallback)})")

    if not LOGIC_DIR.is_dir():
        print(f"нет {LOGIC_DIR}; задай $KDR_GAME_DIR", file=sys.stderr)
        return 1

    GOLD_DIR.mkdir(parents=True, exist_ok=True)
    for filename, header, produce in TABLES:
        rows = produce(emu)
        path = GOLD_DIR / filename
        with path.open("w", encoding="utf-8") as handle:
            handle.write(
                "# снято ИСПОЛНЕНИЕМ байтов kdgame.exe -- tools/gen_gold_m8_trade.py\n"
            )
            handle.write("\t".join(header) + "\n")
            for row in rows:
                handle.write("\t".join(row) + "\n")
        print(f"{path.name}: {len(rows)} строк")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
