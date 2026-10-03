#!/usr/bin/env python3
"""Снять золотые таблицы ПОДСВЕТКИ ИКОНКИ ПРЕДМЕТА (M8, блок F), ИСПОЛНИВ код оригинала.

Две таблицы, обе сняты прогоном настоящих байтов `kdgame.exe` в эмуляторе
(`crates/kdgame/oracle/EMULATOR-ORACLE.md`), а не чтением псевдокода.

* **F1 `icon_variant_fill.tsv`** — синтез трёх дополнительных растров иконки. Три функции,
  `0x484A70` (`_grayed`, `push 0xff` = красный), `0x484B50` (`_hl`, `push 0xffff` = жёлтый) и
  `0x484C30` (`_norank`, `push 0xffffff` = белый), отличаются РОВНО заливкой: у всех трёх один и
  тот же двойной цикл, одна и та же чётность `(x ^ y) & 1 == 0` и один и тот же ключ прозрачности
  `0xFFFF00`. Исполняются циклы целиком:

  | заливка | вход | стоп | заглушки `GetPixel` / `SetPixel` |
  |---|---|---|---|
  | красный | `0x484AD2` | `0x484B2C` | `0x484AF8` / `0x484B1A` |
  | жёлтый  | `0x484BB2` | `0x484C0C` | `0x484BD8` / `0x484BFA` |
  | белый   | `0x484C92` | `0x484CEF` | `0x484CC1` / `0x484CDB` |

  ЗАГЛУШЕНЫ только два вызова GDI на итерацию: импортов в образе нет, а `GetPixel`/`SetPixel`
  ходят в поверхность DirectDraw через `GetDC`. Заглушка держит растр в питоне и отвечает ровно
  то, что ответила бы система. Всё остальное — порядок обхода, чётность, сравнение с ключом,
  границы циклов (`dwHeight` в `[ebp-0x78]`, `dwWidth` в `[ebp-0x74]` — поля `DDSURFACEDESC2`) —
  исполняется НАСТОЯЩЕЕ, и ради него таблица и снималась.

  ⚠️ Что таблица НЕ доказывает: что растр, поверх которого это работает, — копия базовой
  картинки, и что индексы `0..3` соответствуют суффиксам `_hl`/`_grayed`/`_norank`. Первое живёт
  в вызывающем, второе — в именах файлов, которых в ресурсах КДР нет вовсе.

* **F2 `icon_variant_index.tsv`** — выбор варианта, `sub_486360` (`0x486360`). Исполняется
  `0x486363..0x48638F`, то есть обнуление `[+0x6C]`, `cmovne` бита `0x02` (→ `1`) и `cmovne` бита
  `0x04` (→ `2`) в этом порядке, и запись результата обратно в `[+0x6C]`. Заглушек нет ни одной.
  Именно порядок двух `cmovne` и есть то, ради чего таблица снята: `_grayed` перебивает `_hl`.

Самопроверка образа обязательна: байты в шести ключевых точках обязаны быть теми самыми, иначе
таблица получилась бы правдоподобной и неверной.

    .venv-emu/bin/python tools/gen_gold_m8_icon.py

Выход — TSV в `crates/kdgame/oracle/gold/`, который читает
`crates/kdgame/tests/unit/oracle_m8_icon.rs`.
"""

from __future__ import annotations

import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

from emu_oracle import SCRATCH_BASE, Emulator  # noqa: E402

GOLD_DIR = Path(__file__).resolve().parent.parent / "crates/kdgame/oracle/gold"

#: Фальшивый `HDC` — заглушки его только читают со стека и сверяют.
HDC = 0x0BAD_C0DE

#: `DDSURFACEDESC2` в SCRATCH: `dwSize` в `+0`, `dwHeight` в `+8`, `dwWidth` в `+0xC`.
#: Локали функции — `[ebp-0x80]`, поэтому высота это `[ebp-0x78]`, ширина `[ebp-0x74]`.
LOCAL_HEIGHT = 0x78
LOCAL_WIDTH = 0x74
LOCAL_HDC = 0x84

#: Ключ прозрачности, `cmp eax, 0xffff00` — COLORREF `0x00BBGGRR`, то есть голубой.
COLORKEY = 0x00FFFF00

# (имя, вход, стоп, `call GetPixel`, возврат, `call SetPixel`, возврат, «нулевая высота»)
#
# Последний адрес — цель `je` внешнего цикла при `dwHeight == 0`: она лежит ЗА стопом (там
# начинается `ReleaseDC`), поэтому вырожденный растр иначе улетел бы в неотображённую память.
# Заглушка на нём возвращает управление ровно на стоп, ничего не исполняя.
LOOPS = [
    ("grayed", 0x484AD2, 0x484B2C, 0x484AF8, 0x484AFE, 0x484B1A, 0x484B1C, 0x484B33),
    ("hl", 0x484BB2, 0x484C0C, 0x484BD8, 0x484BDE, 0x484BFA, 0x484BFC, 0x484C13),
    ("norank", 0x484C92, 0x484CEF, 0x484CC1, 0x484CC7, 0x484CDB, 0x484CE1, 0x484CF6),
]

#: Байты, которые обязаны лежать по адресу, иначе это не тот образ.
SELF_CHECK = [
    (0x484AF8, bytes.fromhex("ff1580106800")),  # call [GetPixel]
    (0x484AFE, bytes.fromhex("3d00ffff00")),  # cmp eax, 0xffff00
    (0x484B0D, bytes.fromhex("68ff000000")),  # push 0xff  -- красный
    (0x484BED, bytes.fromhex("68ffff0000")),  # push 0xffff -- жёлтый
    (0x484CCE, bytes.fromhex("68ffffff00")),  # push 0xffffff -- белый
    (0x48637C, bytes.fromhex("0f45c6")),  # cmovne eax, esi
]

#: Растры-пробы: (ширина, высота, пиксели построчно). `K` — ключ прозрачности.
K = COLORKEY
PROBES = [
    (0, 0, []),
    (1, 0, []),
    (0, 1, []),
    (1, 1, [0x102030]),
    (1, 1, [K]),
    (2, 2, [0x010203, K, K, 0x040506]),
    (3, 3, [0x111111, 0x222222, 0x333333, K, 0x555555, K, 0x777777, 0x888888, 0x999999]),
    (4, 2, [0x0A0B0C, 0x0D0E0F, K, 0x111213, 0x141516, K, 0x1A1B1C, 0x1D1E1F]),
    (1, 5, [0x202020, K, 0x404040, 0x505050, K]),
    (5, 1, [K, 0x616161, 0x626262, K, 0x646464]),
    (
        4,
        4,
        [
            0x000001,
            0x000002,
            0x000003,
            0x000004,
            0x000005,
            K,
            0x000007,
            0x000008,
            K,
            0x00000A,
            0x00000B,
            K,
            0x00000D,
            0x00000E,
            0x00000F,
            0x000010,
        ],
    ),
]


def _self_check(emu: Emulator) -> None:
    for address, expected in SELF_CHECK:
        actual = bytes(emu.uc.mem_read(address, len(expected)))
        if actual != expected:
            raise SystemExit(
                f"не тот образ: по {address:#x} лежит {actual.hex()}, ждали {expected.hex()}"
            )


def _run_loop(
    emu: Emulator,
    loop: tuple[str, int, int, int, int, int, int, int],
    width: int,
    height: int,
    pixels: list[int],
) -> list[int]:
    _, start, stop, get_call, get_resume, set_call, set_resume, empty_exit = loop
    surface = list(pixels)

    # ⚠️ Заглушка подменяет САМУ инструкцию `call`, то есть срабатывает ДО неё: адреса возврата
    # на стеке ещё нет, и `[esp]` — это первый аргумент, а не он. Заглушка обязана снять
    # аргументы сама (`stdcall`: чистит вызываемый) и продолжить с инструкции ЗА `call`.
    def get_pixel(machine: Emulator) -> int:
        # stdcall GetPixel(HDC, int X, int Y).
        hdc = machine.read_stack(0)
        x = machine.read_stack(4)
        y = machine.read_stack(8)
        if hdc != HDC:
            raise SystemExit(f"GetPixel получил чужой HDC {hdc:#x}")
        if not (0 <= x < width and 0 <= y < height):
            raise SystemExit(f"GetPixel вышел за растр: ({x}, {y}) при {width}x{height}")
        machine.set_reg("eax", surface[y * width + x])
        machine.set_reg("esp", machine.reg("esp") + 12)
        return get_resume

    def set_pixel(machine: Emulator) -> int:
        # stdcall SetPixel(HDC, int X, int Y, COLORREF).
        hdc = machine.read_stack(0)
        x = machine.read_stack(4)
        y = machine.read_stack(8)
        color = machine.read_stack(12)
        if hdc != HDC:
            raise SystemExit(f"SetPixel получил чужой HDC {hdc:#x}")
        if not (0 <= x < width and 0 <= y < height):
            raise SystemExit(f"SetPixel вышел за растр: ({x}, {y}) при {width}x{height}")
        surface[y * width + x] = color
        machine.set_reg("eax", color)
        machine.set_reg("esp", machine.reg("esp") + 16)
        return set_resume

    emu.stub(get_call, get_pixel)
    emu.stub(set_call, set_pixel)
    emu.stub(empty_exit, lambda _machine: stop)
    emu.set_i32(Emulator.local_of_given_frame(LOCAL_HEIGHT), height)
    emu.set_i32(Emulator.local_of_given_frame(LOCAL_WIDTH), width)
    emu.set_i32(Emulator.local_of_given_frame(LOCAL_HDC), HDC)
    emu.run(start=start, stop=stop, ret="eax")
    return surface


def fill_rows(emu: Emulator) -> list[tuple[str, ...]]:
    rows = []
    for loop in LOOPS:
        for width, height, pixels in PROBES:
            out = _run_loop(emu, loop, width, height, pixels)
            rows.append(
                (
                    loop[0],
                    str(width),
                    str(height),
                    ",".join(f"{value:06x}" for value in pixels),
                    ",".join(f"{value:06x}" for value in out),
                )
            )
    return rows


#: `sub_486360` пишет индекс в `[[this+0x20]+0x6C]`; сам объект вида нам не нужен.
VIEW = SCRATCH_BASE + 0x0000
INNER = SCRATCH_BASE + 0x0100
VTABLE = SCRATCH_BASE + 0x0200


def index_rows(emu: Emulator) -> list[tuple[str, ...]]:
    emu.set_i32(VIEW + 0x20, INNER)
    emu.set_i32(INNER, VTABLE)
    rows = []
    for flags in list(range(0, 16)) + [0x02 | 0x04 | 0x80, 0xFF, 0x100, 0x102]:
        emu.set_i32(INNER + 0x6C, 0x7FFF_BEEF)
        emu.run(start=0x486363, stop=0x48638F, regs={"ecx": VIEW}, stack=[flags])
        rows.append((str(flags), str(emu.get_i32(INNER + 0x6C))))
    return rows


TABLES = [
    (
        "icon_variant_fill.tsv",
        ("fill", "width", "height", "input", "output"),
        fill_rows,
    ),
    ("icon_variant_index.tsv", ("flags", "index"), index_rows),
]


def main() -> int:
    emu = Emulator()
    _self_check(emu)
    GOLD_DIR.mkdir(parents=True, exist_ok=True)
    for filename, header, produce in TABLES:
        rows = produce(emu)
        path = GOLD_DIR / filename
        with path.open("w", encoding="utf-8") as handle:
            handle.write(
                "# снято ИСПОЛНЕНИЕМ байтов kdgame.exe -- tools/gen_gold_m8_icon.py\n"
            )
            handle.write("\t".join(header) + "\n")
            for row in rows:
                handle.write("\t".join(row) + "\n")
        print(f"{path.name}: {len(rows)} строк")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
