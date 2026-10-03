#!/usr/bin/env python3
"""Снять золотые таблицы СОБСТВЕННОГО КУРСОРА оригинала (`CMouse`), ИСПОЛНИВ его байты.

Курсор `kdgame.exe` — не системный указатель, а поле объекта `CMouse`: позиция копится из
относительных счётчиков DirectInput и зажимается в прямоугольник, который ставит
`sub_4AD600`. Ровно эта арифметика и решает, ловится ли краевой скролл
(`docs/audit/recon-edge-scroll.md`): порог `< 2.0` берётся не в `[0, W-1]`, а в `[-1, W]`.

Четыре таблицы, все — прогон настоящих байтов в Unicorn (`crates/kdgame/oracle/EMULATOR-ORACLE.md`):

* **C1 `cursor_bounds.tsv`** — `sub_4AD600` (`0x4AD600`), тело `0x4AD611..0x4AD62E`. Четыре
  `mov` из аргументов в поля `+0x54/+0x58/+0x5C/+0x60`. Пропущены только две скобки
  критической секции (`call [0x681144]` / `call [0x681140]`): импортов в образе нет, а к
  раскладке полей они отношения не имеют. Таблица доказывает ПОРЯДОК аргументов — то есть что
  `sub_4AD600(-1, -1, width, height)` с `0x46AE56` даёт `minX=-1, minY=-1, maxX=W, maxY=H`, а
  не какую-нибудь другую перестановку.
* **C2 `cursor_center.tsv`** — `sub_4AD640` (`0x4AD640`), тело `0x4AD651..0x4AD670`:
  `[+0x10] = (float)x`, `[+0x14] = (float)y`. Вызывается СРАЗУ за `sub_4AD600` с
  `(width >> 1, height >> 1)` ([ДИЗ] `0x46AE61..0x46AE79`: `sar eax, 1` дважды), то есть
  СТАРТОВАЯ позиция курсора — центр экрана. Это не догадка порта, а исполненный код.
* **C3 `cursor_clamp_x.tsv`** — ветка ГОРИЗОНТАЛЬНОГО счётчика в опросе устройства,
  `0x4AD1A1..0x4AD262`, целиком и без единой заглушки. Внутри: `x += delta * sensitivity`
  (`0x4AD1B7` + `0x4AD1F3`), накопление кадровой дельты в `+0x18`, и зажим обеих осей парами
  `comiss`/`cmovbe` (`0x4AD202..0x4AD25E`). Флаг заморозки `+0x64` держится нулём: его ветка
  (`jne 0x4AD5AC`) уходит за пределы куска, и к зажиму отношения не имеет.
* **C4 `cursor_clamp_y.tsv`** — ветка ВЕРТИКАЛЬНОГО счётчика, `0x4AD267..0x4AD329`. Не копия
  C3: у неё свой набор локальных слотов и свой порядок `comiss`, и снимается она отдельно
  именно потому, что «наверное симметрично» — это чтение, а не исполнение.

**Чего снять НЕЛЬЗЯ и почему.** Сам опрос `sub_4AD130` целиком: он входит через
`IDirectInputDevice::GetDeviceData` (виртуальный вызов по объекту устройства) и раздаёт ветки
таблицей переходов `jmp [eax*4 + 0x4AD5D4]`. Ни устройства, ни буфера событий в эмуляторе нет,
а подделать их значило бы доказывать СВОЁ представление о DirectInput. Поэтому берутся ровно
две ветки — те, в которые опрос прыгает по `DIMOFS_X` и `DIMOFS_Y`, — с их собственных входов.

    .venv-emu/bin/python tools/gen_gold_cursor.py

Выход — TSV в `crates/kdgame/oracle/gold/`, который читает `crates/kdgame/tests/unit/oracle_cursor.rs`.
"""

from __future__ import annotations

import struct
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

from emu_oracle import SCRATCH_BASE, Emulator  # noqa: E402

GOLD_DIR = Path(__file__).resolve().parent.parent / "crates/kdgame/oracle/gold"

#: Поддельный `CMouse` в SCRATCH. Смещения полей — из самих исполняемых кусков, не из подписей.
CMOUSE = SCRATCH_BASE + 0x0000
F_SENSITIVITY = 0x0C
F_X = 0x10
F_Y = 0x14
F_ACCUM_X = 0x18
F_ACCUM_Y = 0x1C
F_MIN_X = 0x54
F_MIN_Y = 0x58
F_MAX_X = 0x5C
F_MAX_Y = 0x60
F_FROZEN = 0x64

BOUNDS = (0x4AD611, 0x4AD62E)
CENTER = (0x4AD651, 0x4AD670)
CLAMP_X = (0x4AD1A1, 0x4AD262)
CLAMP_Y = (0x4AD267, 0x4AD329)

#: Сырая относительная дельта устройства лежит в `[ebp-0x10]` обеих веток.
RAW_DELTA = Emulator.local_of_given_frame(0x10)

#: Разрешения: шипнутое оконное оригинала, дефолт конструктора `CMouse` и окно порта.
SIZES = [(800, 600), (640, 480), (1600, 1200)]

#: Чувствительность: дефолт реестра `1.7` ([ДИЗ] `sub_4908A0`), единица и две крайности.
SENSITIVITIES = [1.0, 1.7, 0.5, 3.25]

#: Позиции. Обязательны обе точки насыщения (`-1` и `W`) и обе кромки полосы краевого скролла
#: (`2.0` слева, `W-3` справа): именно там «наше чтение» и исполнение могли бы разойтись.
def _positions(size: int) -> list[float]:
    return [
        -1.0,
        -0.5,
        0.0,
        1.0,
        1.9,
        2.0,
        2.1,
        float(size // 2),
        float(size - 4),
        float(size - 3),
        float(size - 2.5),
        float(size - 1),
        float(size),
    ]


#: Сырые счётчики. Большие по модулю нужны затем, чтобы курсор выехал ЗА обе границы.
DELTAS = [-4000, -300, -37, -3, -1, 0, 1, 3, 37, 300, 4000]


def _bits(value: float) -> str:
    return struct.pack("<f", value).hex()


def _self_check(emu: Emulator) -> None:
    """Не тот образ — выйти с ошибкой, а не снять правдоподобную чушь."""
    probes = [
        (0x4AD611, "8b4508", "sub_4AD600: mov eax,[ebp+8] -- первый аргумент границ"),
        (0x4AD614, "894654", "sub_4AD600: mov [esi+0x54], eax -- minX"),
        (0x4AD62B, "894660", "sub_4AD600: mov [esi+0x60], eax -- maxY"),
        (0x4AD651, "660f6e4508", "sub_4AD640: movd xmm0,[ebp+8] -- позиция целым"),
        (0x4AD65E, "f30f114610", "sub_4AD640: movss [esi+0x10], xmm0"),
        (0x46AE56, "6aff6aff", "0x46AE56: push -1; push -1 -- минимумы границ"),
        (0x46AE6C, "d1f8", "0x46AE6C: sar eax,1 -- половина высоты в стартовую позицию"),
        (0x4AD1A1, "807f6400", "ветка X: cmp byte [edi+0x64], 0 -- флаг заморозки"),
        (0x4AD1B7, "f30f59cb", "ветка X: mulss xmm1, xmm3 -- дельта * чувствительность"),
        (0x4AD1F3, "f30f58d1", "ветка X: addss xmm2, xmm1 -- позиция += дельта"),
        (0x4AD215, "0f46ca", "ветка X: cmovbe ecx, edx -- max(x, minX)"),
        (0x4AD267, "807f6400", "ветка Y: cmp byte [edi+0x64], 0"),
        (0x4AD2C8, "f30f58d4", "ветка Y: addss xmm2, xmm4 -- позиция += дельта"),
        (0x4AD309, "0f46ce", "ветка Y: cmovbe ecx, esi"),
    ]
    for address, expected, what in probes:
        actual = bytes(emu.uc.mem_read(address, len(expected) // 2)).hex()
        if actual != expected:
            raise SystemExit(f"[{address:#x}] {actual} != {expected} ({what})")
        print(f"  [{address:#x}] {expected} -- {what}")


# -- C1: границы ------------------------------------------------------------------------------


def bounds_rows(emu: Emulator) -> list[tuple[str, ...]]:
    #: ⚠️ Четвёрки ПОПАРНО РАЗЛИЧНЫ намеренно. На `(-1, -1, W, H)` таблица вышла бы
    #: тождественной, и любая перестановка аргументов прошла бы её зелёной; здесь же каждая
    #: перестановка видна. Настоящий вызов (`0x46AE56`) стоит первой строкой.
    calls = [(-1, -1, 800, 600), (-1, -2, 800, 600), (11, 22, 33, 44), (0, -7, 1600, 1200)]
    rows = []
    for a1, a2, a3, a4 in calls:
        emu.run(
            start=BOUNDS[0],
            stop=BOUNDS[1],
            stack=[a1, a2, a3, a4],
            regs={"esi": CMOUSE},
        )
        rows.append(
            (
                str(a1),
                str(a2),
                str(a3),
                str(a4),
                str(emu.get_i32(CMOUSE + F_MIN_X)),
                str(emu.get_i32(CMOUSE + F_MIN_Y)),
                str(emu.get_i32(CMOUSE + F_MAX_X)),
                str(emu.get_i32(CMOUSE + F_MAX_Y)),
            )
        )
    return rows


# -- C2: стартовая позиция --------------------------------------------------------------------


def center_rows(emu: Emulator) -> list[tuple[str, ...]]:
    rows = []
    for width, height in SIZES + [(641, 481), (1601, 1201)]:
        # ровно то, что кладёт вызывающий: `sar eax, 1` над каждым размером.
        x, y = width >> 1, height >> 1
        emu.run(start=CENTER[0], stop=CENTER[1], stack=[x, y], regs={"esi": CMOUSE})
        rows.append(
            (
                str(width),
                str(height),
                str(x),
                str(y),
                _bits(emu.get_f32(CMOUSE + F_X)),
                _bits(emu.get_f32(CMOUSE + F_Y)),
            )
        )
    return rows


# -- C3/C4: накопление и зажим ------------------------------------------------------------------


def _clamp_run(
    emu: Emulator,
    span: tuple[int, int],
    position: tuple[float, float],
    bounds: tuple[int, int, int, int],
    sensitivity: float,
    delta: int,
) -> tuple[float, float, float, float]:
    emu.set_f32(CMOUSE + F_SENSITIVITY, sensitivity)
    emu.set_f32(CMOUSE + F_X, position[0])
    emu.set_f32(CMOUSE + F_Y, position[1])
    emu.set_f32(CMOUSE + F_ACCUM_X, 0.0)
    emu.set_f32(CMOUSE + F_ACCUM_Y, 0.0)
    emu.set_i32(CMOUSE + F_MIN_X, bounds[0])
    emu.set_i32(CMOUSE + F_MIN_Y, bounds[1])
    emu.set_i32(CMOUSE + F_MAX_X, bounds[2])
    emu.set_i32(CMOUSE + F_MAX_Y, bounds[3])
    emu.set_i32(CMOUSE + F_FROZEN, 0)
    emu.set_i32(RAW_DELTA, delta)
    emu.run(start=span[0], stop=span[1], regs={"edi": CMOUSE})
    return (
        emu.get_f32(CMOUSE + F_X),
        emu.get_f32(CMOUSE + F_Y),
        emu.get_f32(CMOUSE + F_ACCUM_X),
        emu.get_f32(CMOUSE + F_ACCUM_Y),
    )


def clamp_rows(emu: Emulator, span: tuple[int, int]) -> list[tuple[str, ...]]:
    rows = []
    for width, height in SIZES:
        bounds = (-1, -1, width, height)
        for sensitivity in SENSITIVITIES:
            for x in _positions(width):
                for y in _positions(height):
                    for delta in DELTAS:
                        out = _clamp_run(emu, span, (x, y), bounds, sensitivity, delta)
                        rows.append(
                            (
                                _bits(x),
                                _bits(y),
                                str(bounds[0]),
                                str(bounds[1]),
                                str(bounds[2]),
                                str(bounds[3]),
                                _bits(sensitivity),
                                str(delta),
                                _bits(out[0]),
                                _bits(out[1]),
                                _bits(out[2]),
                                _bits(out[3]),
                            )
                        )
    return rows


def write(name: str, header: tuple[str, ...], rows: list[tuple[str, ...]]) -> None:
    GOLD_DIR.mkdir(parents=True, exist_ok=True)
    path = GOLD_DIR / name
    with path.open("w", encoding="utf-8") as out:
        out.write("# снято ИСПОЛНЕНИЕМ байтов kdgame.exe -- tools/gen_gold_cursor.py\n")
        out.write("\t".join(header) + "\n")
        for row in rows:
            out.write("\t".join(row) + "\n")
    print(f"{path.relative_to(GOLD_DIR.parents[3])}: {len(rows)} строк")


CLAMP_HEADER = (
    "x_f32",
    "y_f32",
    "min_x",
    "min_y",
    "max_x",
    "max_y",
    "sensitivity_f32",
    "raw_delta",
    "out_x_f32",
    "out_y_f32",
    "accum_x_f32",
    "accum_y_f32",
)


def main() -> None:
    emu = Emulator()
    print(f"образ: {emu.path}")
    _self_check(emu)
    write(
        "cursor_bounds.tsv",
        ("arg1", "arg2", "arg3", "arg4", "min_x", "min_y", "max_x", "max_y"),
        bounds_rows(emu),
    )
    write(
        "cursor_center.tsv",
        ("width", "height", "arg_x", "arg_y", "x_f32", "y_f32"),
        center_rows(emu),
    )
    write("cursor_clamp_x.tsv", CLAMP_HEADER, clamp_rows(emu, CLAMP_X))
    write("cursor_clamp_y.tsv", CLAMP_HEADER, clamp_rows(emu, CLAMP_Y))


if __name__ == "__main__":
    main()
