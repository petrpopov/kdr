#!/usr/bin/env python3
"""Снять золотые таблицы ПАНИКИ, ИСПОЛНИВ код оригинала.

Два куска, и оба исполняются:

* **`sub_57EC90`, арифметическая плита `0x57EF14..0x57EF85`** — четыре процента строки
  `panic.txt` превращаются в накопительное распределение на `[0,1]`. Весь остальной парсер —
  STL-строки и вызовы через IAT, эмулировать его нечем; но ВСЯ арифметика собрана в одну
  плиту без единого `call`, и её видно целиком (дизассемблер):

      xmm3 = [0x6822EC]                  ; множитель 0.01f
      xmm0 = p0*k ; xmm1 = p1*k ; xmm2 = p2*k
      xmm1 += xmm0                       ; b1
      [ebp-0x1C4] = xmm0                 ; b0
      xmm0 = p3*k
      xmm2 += xmm1                       ; b2
      [ebp-0x1C0] = xmm1 ; [ebp-0x1BC] = xmm2
      xmm2 += xmm0                       ; b3
      comiss xmm2, [0x694AEC]            ; потолок
      ja   -> исключение
      [ebp-0x1B8] = xmm2

  Потолок читается из образа исполнением, а не выписывается сюда числом.

* **`sub_57FEE0`** — выбор состояния целиком. Функция ходит по вектору 20-байтных записей
  (`[this]`/`[this+4]`, шаг `0x14`), поэтому её память раскладывается руками: в SCRATCH
  кладётся ШИПНУТАЯ таблица `Scripts/Logic/panic.txt`, границы которой посчитаны первой
  плитой — то есть таблица в памяти получена исполнением, а не арифметикой этого скрипта.
  Единственная подмена — `call sub_510BE0` (бросок ГПСЧ): он возвращает результат через x87
  `fld`/`fstp`, которых Unicorn не моделирует, а сам бросок уже покрыт `rng_real_draw.tsv`.
  Заглушка кладёт заданный бросок прямо в `[ebp-4]` и продолжает СРАЗУ ПОСЛЕ `fstp`.

⚠️ Оригинал, не найдя НИ ОДНОЙ границы `>= броска`, переходит к СЛЕДУЮЩЕЙ подходящей строке
и бросает заново, а исчерпав их — возвращает `0`. На шипнутых данных это недостижимо
(последняя граница каждой строки ровно `1.0`, а `sub_510BE0` строго меньше единицы), поэтому
область брошена в отдельную таблицу `panic_state_beyond_roll.tsv`.

Выход — TSV в `crates/kdgame/oracle/gold/`, дифф — `crates/kdgame/tests/unit/oracle_m7_panic.rs`.

    .venv-emu/bin/python tools/gen_gold_panic.py
"""

from __future__ import annotations

import struct
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

from emu_oracle import SCRATCH_BASE, Emulator  # noqa: E402

GOLD_DIR = Path(__file__).resolve().parent.parent / "crates/kdgame/oracle/gold"


def _f32(value: float) -> float:
    return struct.unpack("<f", struct.pack("<f", value))[0]


def _hex32(value: float) -> str:
    return f"{struct.unpack('<I', struct.pack('<f', value))[0]:08x}"


def _next_up(value: float) -> float:
    bits = struct.unpack("<I", struct.pack("<f", _f32(value)))[0]
    return struct.unpack("<f", struct.pack("<I", bits + 1))[0]


def _next_down(value: float) -> float:
    bits = struct.unpack("<I", struct.pack("<f", _f32(value)))[0]
    if bits == 0:
        return 0.0  # ниже нуля сетка не нужна: бросок замкнут снизу нулём
    return struct.unpack("<f", struct.pack("<I", bits - 1))[0]


# -- 1. Плита накопительных границ ------------------------------------------------------
#
# Вход -- сразу на `movss xmm3, [0x6822EC]`; к этому моменту четыре процента уже разобраны и
# лежат в локальных. Стоп -- на первой инструкции ветки БЕЗ переполнения. Ветку С
# переполнением ловим заглушкой на её цели, которая ставит флаг и уводит на тот же стоп.
CUMULATIVE_START = 0x57EF14
CUMULATIVE_STOP = 0x57EF85
CUMULATIVE_THROW = 0x57F07C

#: `[ebp-0x1C4]`, `[ebp-0x1C0]`, `[ebp-0x1BC]`, `[ebp-0x1B8]` -- и вход (проценты), и выход
#: (границы). Функция запущена ПОСЛЕ пролога, поэтому `ebp` -- кадр харнесса.
PERCENT_LOCALS = (0x1C4, 0x1C0, 0x1BC, 0x1B8)

#: Байт под флаг «сработала ветка исключения». Лежит в SCRATCH, а не в образе.
OVERFLOW_FLAG = SCRATCH_BASE + 0x10


def cumulative_bounds(emu: Emulator, percents: tuple[float, ...]) -> tuple[list[float], bool]:
    """Прогнать плиту на четырёх процентах; вернуть четыре границы и флаг переполнения."""
    for offset, percent in zip(PERCENT_LOCALS, percents):
        emu.set_f32(Emulator.local_of_given_frame(offset), percent)
    emu.set_i32(OVERFLOW_FLAG, 0)
    emu.run(
        start=CUMULATIVE_START,
        stop=CUMULATIVE_STOP,
        # `esi` -- объект-вектор, который читает ветка БЕЗ переполнения на самом стопе.
        regs={"esi": SCRATCH_BASE + 0x20},
        ret="eax",
    )
    bounds = [
        emu.get_f32(Emulator.local_of_given_frame(offset)) for offset in PERCENT_LOCALS
    ]
    return bounds, emu.get_i32(OVERFLOW_FLAG) != 0


def install_overflow_probe(emu: Emulator) -> None:
    """Заглушка на цели `ja`: помечает переполнение и уводит на общий стоп."""

    def probe(emulator: Emulator) -> int:
        emulator.set_i32(OVERFLOW_FLAG, 1)
        return CUMULATIVE_STOP

    emu.stub(CUMULATIVE_THROW, probe)


#: Шипнутый `Scripts/Logic/panic.txt` -- семь строк, порог + четыре процента.
SHIPPED_PANIC_TXT = [
    (60, (100.0, 0.0, 0.0, 0.0)),
    (50, (90.0, 0.0, 10.0, 0.0)),
    (40, (70.0, 10.0, 20.0, 0.0)),
    (30, (40.0, 20.0, 30.0, 10.0)),
    (20, (30.0, 20.0, 30.0, 20.0)),
    (10, (10.0, 30.0, 40.0, 20.0)),
    (0, (0.0, 25.0, 50.0, 25.0)),
]

#: Сетка процентов: шипнутые строки, точная сотня, ноль, и обе стороны потолка `1.0 + 1 ulp`.
#: Точку РОВНО на потолке текстом набрать нельзя, поэтому она строится битами.
def percent_grid() -> list[tuple[float, ...]]:
    grid: list[tuple[float, ...]] = [percents for _, percents in SHIPPED_PANIC_TXT]
    grid.extend(
        [
            (0.0, 0.0, 0.0, 0.0),
            (25.0, 25.0, 25.0, 25.0),
            (33.0, 33.0, 33.0, 1.0),
            (1.0, 1.0, 1.0, 1.0),
            (100.0, 100.0, 0.0, 0.0),  # ровно 2.0 -- заведомо за потолком
            (60.0, 60.0, 0.0, 0.0),  # 1.2 -- строка из юнит-теста порта
            (-10.0, 110.0, 0.0, 0.0),  # отрицательный процент, сумма всё ещё 100
            (100.0, 0.0, 0.0, 0.0),
            # Ровно потолок и ровно на шаг выше: считаем нужный процент обратным ходом из
            # множителя, чтобы сумма легла именно туда.
            (100.0, _f32(_f32(_next_up(1.0) - 1.0) / _f32(0.01)), 0.0, 0.0),
            (100.0, _f32(_f32(_next_up(_next_up(1.0)) - 1.0) / _f32(0.01)), 0.0, 0.0),
            (99.9, 0.1, 0.0, 0.0),
            (0.0, 0.0, 0.0, 100.0),
        ]
    )
    return grid


def cumulative_rows(emu: Emulator) -> list[tuple[str, ...]]:
    install_overflow_probe(emu)
    rows: list[tuple[str, ...]] = []
    for percents in percent_grid():
        bounds, overflow = cumulative_bounds(emu, percents)
        rows.append(
            (
                # Десятичная запись КАЖДОГО процента -- ровно та строка, которую можно
                # положить в `panic.txt`. `repr` числа, пришедшего из `f32`, разбирается
                # обратно в тот же `f32` (проверяется соседней колонкой с битами).
                *(repr(_f32(p)) for p in percents),
                *(_hex32(_f32(p)) for p in percents),
                *(_hex32(b) for b in bounds),
                "1" if overflow else "0",
            )
        )
    return rows


# -- 2. sub_57FEE0: выбор состояния -----------------------------------------------------
#
# Функция запускается СО СВОЕГО пролога: у неё `mov esp, ebp; pop ebp; ret 4`, и ловушка
# возврата харнесса ловит оба её выхода.
SELECT_START = 0x57FEE0
SELECT_STOP = 0x57FF60
#: `call sub_510BE0` и следующий за ним `fstp dword ptr [ebp-4]` -- подменяются парой.
SELECT_RNG_CALL = 0x57FF0F
SELECT_AFTER_FSTP = 0x57FF17
#: `[ebp-4]` функции, запущенной со своего пролога.
SELECT_ROLL_LOCAL = 4

#: Объект-вектор и его данные.
VECTOR = SCRATCH_BASE + 0x200
RECORDS = SCRATCH_BASE + 0x400
RECORD_SIZE = 0x14


def lay_out_table(emu: Emulator, rows: list[tuple[int, list[float]]]) -> None:
    """Разложить вектор 20-байтных записей так, как его видит `sub_57FEE0`."""
    emu.set_i32(VECTOR, RECORDS)
    emu.set_i32(VECTOR + 4, RECORDS + RECORD_SIZE * len(rows))
    for index, (threshold, bounds) in enumerate(rows):
        base = RECORDS + RECORD_SIZE * index
        emu.set_i32(base, threshold)
        for slot, bound in enumerate(bounds):
            emu.set_f32(base + 4 + 4 * slot, bound)


def install_rng_stub(emu: Emulator, roll_box: list[float]) -> None:
    """Подменить бросок ГПСЧ заданным числом, положив его туда же, куда клал бы `fstp`."""

    def handler(emulator: Emulator) -> int:
        emulator.set_f32(Emulator.local_of_own_frame(SELECT_ROLL_LOCAL), roll_box[0])
        return SELECT_AFTER_FSTP

    emu.stub(SELECT_RNG_CALL, handler)


def select_state(emu: Emulator, morale: int, roll_box: list[float], roll: float) -> int:
    roll_box[0] = roll
    return emu.run(
        start=SELECT_START,
        stop=SELECT_STOP,
        regs={"ecx": VECTOR},
        stack=[morale],
        own_prologue=True,
        ret="eax",
    )


#: Мораль: обе стороны каждого из семи порогов, плюс за обоими концами.
MORALE_GRID = [
    -100,
    -1,
    0,
    1,
    9,
    10,
    11,
    19,
    20,
    21,
    29,
    30,
    31,
    39,
    40,
    41,
    49,
    50,
    51,
    59,
    60,
    61,
    100,
]


def roll_grid(bounds_by_row: list[list[float]]) -> list[float]:
    """Обе стороны КАЖДОЙ границы КАЖДОЙ строки плюс концы замкнутого диапазона броска."""
    rolls: set[float] = {0.0, _next_up(0.0), 1.0, _next_down(1.0), 0.5}
    for bounds in bounds_by_row:
        for bound in bounds:
            rolls.add(_f32(bound))
            rolls.add(_next_down(_f32(bound)))
            rolls.add(_next_up(_f32(bound)))
    return sorted(value for value in rolls if 0.0 <= value <= 1.0)


def _shipped_bounds(emu: Emulator) -> list[list[float]]:
    """Границы шипнутых строк — ПОСЧИТАННЫЕ ТОЙ ЖЕ плитой оригинала, не этим скриптом."""
    install_overflow_probe(emu)
    table: list[list[float]] = []
    for _, percents in SHIPPED_PANIC_TXT:
        bounds, overflow = cumulative_bounds(emu, percents)
        assert not overflow, "шипнутая строка не может переполнять потолок"
        table.append(bounds)
    return table


def state_rows(emu: Emulator) -> list[tuple[str, ...]]:
    bounds_by_row = _shipped_bounds(emu)
    lay_out_table(
        emu,
        [
            (threshold, bounds)
            for (threshold, _), bounds in zip(SHIPPED_PANIC_TXT, bounds_by_row)
        ],
    )
    roll_box = [0.0]
    install_rng_stub(emu, roll_box)
    rows: list[tuple[str, ...]] = []
    for morale in MORALE_GRID:
        for roll in roll_grid(bounds_by_row):
            index = select_state(emu, morale, roll_box, roll)
            rows.append((str(morale), _hex32(roll), str(index)))
    return rows


def beyond_rows(emu: Emulator) -> list[tuple[str, ...]]:
    """Броски ЗА замкнутым диапазоном: ни одна граница строки их не накрывает.

    Оригинал в этом случае идёт к следующей подходящей строке и бросает заново, а исчерпав
    строки — возвращает `0`. Недостижимо на шипнутых данных (`sub_510BE0` строго меньше `1.0`,
    а последняя граница каждой строки ровно `1.0`), поэтому таблица отдельная.
    """
    bounds_by_row = _shipped_bounds(emu)
    lay_out_table(
        emu,
        [
            (threshold, bounds)
            for (threshold, _), bounds in zip(SHIPPED_PANIC_TXT, bounds_by_row)
        ],
    )
    roll_box = [0.0]
    install_rng_stub(emu, roll_box)
    rows: list[tuple[str, ...]] = []
    for morale in (0, 30, 60):
        for roll in (_next_up(1.0), _f32(1.5), _f32(2.0)):
            index = select_state(emu, morale, roll_box, roll)
            rows.append((str(morale), _hex32(roll), str(index)))
    return rows


TABLES = [
    (
        "panic_cumulative_bounds.tsv",
        (
            "normal_pct",
            "shock_pct",
            "panic_pct",
            "berserk_pct",
            "normal_pct_f32",
            "shock_pct_f32",
            "panic_pct_f32",
            "berserk_pct_f32",
            "bound0_f32",
            "bound1_f32",
            "bound2_f32",
            "bound3_f32",
            "overflows",
        ),
        cumulative_rows,
    ),
    ("panic_state_of_roll.tsv", ("morale", "roll_f32", "state_index"), state_rows),
    (
        "panic_state_beyond_roll.tsv",
        ("morale", "roll_f32", "state_index"),
        beyond_rows,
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
                "# снято ИСПОЛНЕНИЕМ байтов kdgame.exe -- tools/gen_gold_panic.py\n"
            )
            handle.write("\t".join(header) + "\n")
            for row in rows:
                handle.write("\t".join(row) + "\n")
        print(f"{path.name}: {len(rows)} строк")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
