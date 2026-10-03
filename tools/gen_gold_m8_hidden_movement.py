#!/usr/bin/env python3
"""Снять золотые таблицы блока 9 вехи M8 (экран скрытого хода), ИСПОЛНИВ код оригинала.

Две таблицы, обе — кандидаты из `docs/audit/m8/recon-hidden-movement-screen.md` §4:

* `hm_progress_width.tsv` — `sub_475000`, ширина полосы прогресса. Исполняется арифметический
  блок `0x475050..0x47506D` целиком:

      movd xmm1,[ebx+0x60]; cvtdq2ps xmm1,xmm1   ; (float)full_width
      movd xmm0,esi;        mulss xmm1,[ebp+8]   ; full_width * f
      cvtdq2ps xmm0,xmm0;   addss xmm1,xmm0      ; + (float)x1
      cvttss2si eax,xmm1                          ; (int), УСЕЧЕНИЕ К НУЛЮ

  Таблица держит ровно то, что прозой не удержишь: одинарную точность на всём пути, порядок
  «умножить, потом прибавить `x1`» и единственное усечение в конце. Читать `f` как `f64` или
  округлять — и граница полосы уедет на пиксель, а тест по нашему же чтению это примет.

* `hm_backdrop_index.tsv` — `sub_474D10`, выбор кадра фона. Исполняется от собственного пролога
  до самого `call sub_4BC060`, а индекс снимается со стека — то есть таблицей доказана вся
  арифметика выбора и НЕ доказан `Static::SetState`, у которого свой тест.

  Дизассемблер (`0x474D10..0x474D57`) поправляет две вещи в реконе:
  ветка `a2 == 0` — НИЖНЯЯ половина (`rand() % half`), ветка `a2 == 1` — верхняя
  (`rand() % half + half`); деление — `idiv`, ЗНАКОВОЕ, и берётся остаток `edx`.

    .venv-emu/bin/python tools/gen_gold_m8_hidden_movement.py

Читает таблицы `crates/kdgame/tests/unit/oracle_m8_hidden_movement.rs`.

## Чего эмулятор здесь НЕ исполняет

* `sub_475000` зовёт слот 21 виджета-обёртки (`getRegion`) и `sub_4BA8C0` (`setRegion`).
  Оба — доступ к объекту, не арифметика: первый только достаёт `x1`, который здесь задан
  входом, второй записывает готовый результат. Поэтому исполняется середина функции, а не
  вся она.
* `sub_474D10` зовёт CRT `rand()` через IAT (`call dword ptr [0x681248]`), а импортов в образе
  нет. Значение броска подменено заглушкой и стоит в таблице ВХОДОМ — так таблица проверяет
  выбор индекса, а не генератор, у которого свой оракл (`rng_real_draw.tsv`).
"""

from __future__ import annotations

import struct
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

from emu_oracle import SCRATCH_BASE, Emulator  # noqa: E402

GOLD_DIR = Path(__file__).resolve().parent.parent / "crates/kdgame/oracle/gold"

#: Поддельный `HiddenMovementScreen`: нужны только `+0x54` (виджет фона), `+0x60` (полная
#: ширина обёртки) и `+0x64` (половина набора картинок).
SCREEN = SCRATCH_BASE + 0x0000
#: Поддельный `Static`, на который смотрит `+0x54`. Ни одно поле не читается: вызов
#: `sub_4BC060` не доходит до исполнения, прогон останавливается на нём.
STATIC = SCRATCH_BASE + 0x0100

#: Арифметический блок `sub_475000`.
PROGRESS_START = 0x0047_5050
PROGRESS_STOP = 0x0047_506D

#: `sub_474D10` от пролога; две ветки, два вызова `sub_4BC060`.
PICK_ENTRY = 0x0047_4D10
PICK_RAND_UPPER = 0x0047_4D25
PICK_CALL_UPPER = 0x0047_4D34
PICK_RAND_LOWER = 0x0047_4D3F
PICK_CALL_LOWER = 0x0047_4D4D


def _hex32(value: float) -> str:
    """Битовый узор `f32` — эпсилон спрятал бы ровно ту ошибку, ради которой всё и делается."""
    return f"0x{struct.unpack('<I', struct.pack('<f', value))[0]:08X}"


# -- полоса прогресса ------------------------------------------------------------------


def _f32(bits: int) -> float:
    return struct.unpack("<f", struct.pack("<I", bits))[0]


#: Доли, на которых `f32`-путь оригинала и «то же самое в `f64`» дают РАЗНЫЙ пиксель. Найдены
#: перебором; без них таблица приняла бы порт, считающий в двойной точности, — а именно про
#: одинарную точность эта функция и есть.
DISCRIMINATING = {
    (453, 172): _f32(0x3E9F_5D3E),  # 313 против 312
    (453, 0): _f32(0x3EA3_E29D),  # 145 против 144
    (100, 10): _f32(0x3F05_1EB8),  # 62 против 61
    (7, 3): _f32(0x3F7F_FFFF),  # 10 против 9
}


def progress_rows(emu: Emulator) -> list[tuple[str, ...]]:
    rows: list[tuple[str, ...]] = []
    # Шипнутая обёртка -- 453 пикселя от x1 = 172; плюс вырожденные и «некруглые» ширины.
    for full_width, x1 in ((453, 172), (453, 0), (100, 10), (1, 0), (0, 172), (7, 3)):
        fractions = [
            0.0,
            1.0 / 3.0,
            0.1,
            0.25,
            0.5,
            0.5001,
            0.75,
            0.9999,
            1.0,
            # За пределами [0,1] функция не защищается ничем -- это тоже часть поведения.
            1.5,
            -0.25,
        ]
        if (full_width, x1) in DISCRIMINATING:
            fractions.append(DISCRIMINATING[(full_width, x1)])
        for fraction in fractions:
            emu.set_i32(SCREEN + 0x60, full_width)
            x2 = emu.run(
                PROGRESS_START,
                PROGRESS_STOP,
                regs={"ebx": SCREEN, "esi": x1},
                stack=[float(fraction)],
                ret="eax",
            )
            rows.append((str(full_width), str(x1), _hex32(fraction), str(x2)))
    return rows


# -- выбор кадра фона ------------------------------------------------------------------


def _pick(emu: Emulator, half: int, draw: int, upper: bool) -> int:
    """Индекс, который функция ПЕРЕДАЁТ в `Static::SetState`, снятый со стека вызова."""
    rand_at = PICK_RAND_UPPER if upper else PICK_RAND_LOWER
    stop_at = PICK_CALL_UPPER if upper else PICK_CALL_LOWER

    def rand_stub(machine: Emulator) -> int:
        machine.set_reg("eax", draw)
        return rand_at + 6  # длина `call dword ptr [imm32]`

    emu.stub(rand_at, rand_stub)
    emu.set_i32(SCREEN + 0x54, STATIC)
    emu.set_i32(SCREEN + 0x64, half)
    emu.run(
        PICK_ENTRY,
        stop_at,
        regs={"ecx": SCREEN},
        stack=[1 if upper else 0],
        ret="eax",
        own_prologue=True,
    )
    return struct.unpack("<i", struct.pack("<I", emu.read_stack(0)))[0]


def backdrop_rows(emu: Emulator) -> list[tuple[str, ...]]:
    rows: list[tuple[str, ...]] = []
    # `half = 6` -- шипнутое значение (12 картинок). Остальные ловят и `+half`, и остаток.
    for half in (6, 1, 3, 5):
        for draw in (0, 1, 2, 5, 6, 7, 11, 12, 41, 32767):
            for upper in (False, True):
                index = _pick(emu, half, draw, upper)
                rows.append((str(half), str(draw), "1" if upper else "0", str(index)))
    return rows


def write(name: str, header: tuple[str, ...], rows: list[tuple[str, ...]]) -> None:
    GOLD_DIR.mkdir(parents=True, exist_ok=True)
    path = GOLD_DIR / name
    with path.open("w", encoding="utf-8") as handle:
        handle.write("\t".join(header) + "\n")
        for row in rows:
            handle.write("\t".join(row) + "\n")
    print(f"{path.name}: {len(rows)} строк")


def main() -> int:
    emu = Emulator()
    write(
        "hm_progress_width.tsv",
        ("full_width", "x1", "fraction_bits", "x2"),
        progress_rows(emu),
    )
    write(
        "hm_backdrop_index.tsv",
        ("half", "draw", "upper", "index"),
        backdrop_rows(Emulator()),
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
