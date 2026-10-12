#!/usr/bin/env python3
"""Снять золотые таблицы ГЕОМЕТРИИ СЕТКИ СЛОТОВ (M8, блок 3), ИСПОЛНИВ код оригинала.

Четыре таблицы. Все четыре сняты прогоном настоящих байтов `kdgame.exe` в эмуляторе
(`crates/kdgame/oracle/EMULATOR-ORACLE.md`), а не чтением псевдокода:

* **G1 `sub_485EE0` (`0x485EE0`) целиком** — пиксель в координаты ячейки. Функция четыре раза
  зовёт один и тот же виртуальный геттер (`call [eax+0x54]` по объекту `[this+0x3C]`) и берёт у
  результата четыре поля: `x -= [o+0x10]; x -= [o+0x24]`, `y -= [o+0x14]; y -= [o+0x28]`.
  ЗАГЛУШЕНЫ ровно эти четыре `call` (0x485EEE / 0x485EF9 / 0x485F04 / 0x485F12): каждая кладёт в
  `eax` адрес поддельного объекта в SCRATCH — то же самое, что вернул бы настоящий геттер.
  Деление на десять (`imul 0x66666667; sar edx,2; shr ecx,31; add ecx,edx` — 0x485F21)
  исполняется НАСТОЯЩЕЕ, и именно ради него таблица и снималась.
* **G2 `sub_485470` (`0x485470`) целиком** — «пригодна ли ячейка». Внутри — НАСТОЯЩИЙ `call
  0x485EE0` (то есть G1 исполняется ещё раз, уже как подпрограмма), три проверки границ и
  сравнение ТОЛЬКО с двойкой (`cmp dword [ecx+ebx*4], 2; setne al` — 0x4854CE). Заглушены те же
  четыре геттера внутри `sub_485EE0`; сам `sub_485470` не заглушен нигде.
  ⚠️ Аргументы у него ПИКСЕЛЬНЫЕ, а не клеточные: порт разделил эту функцию на
  `Grid::pixel_to_cell` + `Grid::cell_is_open`, поэтому дифф-тест их СОСТАВЛЯЕТ.
* **G3 `sub_486080` (`0x486080`) целиком, без единой заглушки** — заливка прямоугольника ячеек.
  Ни одного вызова, только два цикла и запись. `std::vector<std::vector<int>>` разложен в SCRATCH
  руками (см. `_build_grid`): внешний вектор — `begin` в `[this+0x14]`, `end` в `[this+0x18]`,
  шаг 12 байт на строку; внутренний — `begin/end/cap` по три указателя. Раскладка не выдумана: её
  ЗАДАЁТ сам `sub_485470` (`([edi+4]-[edi])>>2` — размер строки, `([this+0x18]-[this+0x14])/12` —
  число строк) и `sub_486080` (`[rows + 12*y]`, потом `[row + 4*x]`).
* **G4 `sub_4860E0` (`0x4860E0`) ДО начала работы с вектором** — конструктор: раскладка полей и
  пиксельный регион. Исполняется `0x4860E0..0x486148`, то есть пролог SEH, четыре записи полей
  (`+4` = x, `+8` = y, `+0xC` = width, `+0x10` = height) и вычисление региона
  (`lea eax,[ebx+ebx*4]; lea eax,[esi+eax*2]` — 0x486129, то самое «десять»). Заглушены два
  вызова: виртуальный геттер `0x48613E` (кладёт в `eax` поддельный виджет) и `0x4BA8C0` —
  СЕТТЕР региона, чья заглушка ЗАПОМИНАЕТ четыре аргумента со стека; это и есть выход таблицы.
  Нулевая страница отображается (`mem_map(0, 0x1000)`), потому что пролог строит кадр SEH через
  `fs:[0]`, а сегмент FS у Unicorn нулевой.

**Чего снять НЕ УДАЛОСЬ и почему.** Хвост `sub_4860E0` (`0x486148..0x48622F`) — создание самого
`vector<vector<int>>`: `vector::erase` (`0x486B40`), медленный путь `vector::insert`
(`0x4869F0`, `0x627090`) и `sub_483350`. Пущенный целиком, он проходит РОВНО 137 инструкций и
умирает на `0x486A54  call dword ptr [0x681AD4]` — это `operator new` через IAT, а импортов в
образе нет: слот держит невязанный `0x2E892C`, туда и уходит выборка
(`UC_ERR_FETCH_UNMAPPED, первый сбой доступа по 0x2e892c`). Подделывать аллокатор значило бы
доказывать СВОЁ представление о раскладке вектора вместо байтов оригинала. Следующий лид, если
понадобится: заглушить `0x4869F0`/`0x627090`/`0x486B40` целиком (как в `gen_gold_m8_text.py`
заглушен STLport) и выдавать блоки из SCRATCH-аллокатора; ценность низкая — единственное, что
этот хвост считает, это «строк ровно `height`, в строке ровно `width` нулей», а размеры уже
доказаны G4 и G2 (последняя читает их у РАЗЛОЖЕННОГО вектора).

⚠️ Границы диапазонов и адреса заглушек сверены дизассемблером
(`python3 tools/pe_disasm.py ~/Developer/projects/main/kdr-recon/kdgame/bin/kdgame.exe 0x485EE0 0x485F60`), а не
псевдокодом: вход, поставленный на СОСЕДНИЙ адрес, даёт правдоподобную и неверную таблицу.
Поэтому же генератор начинает с самопроверки образа: байты в шести ключевых точках обязаны быть
теми самыми. Не тот образ — выход с ошибкой, а не молча правдоподобная чушь.

    .venv-emu/bin/python tools/gen_gold_m8_grid.py

Выход — TSV в `crates/kdgame/oracle/gold/`, который читает
`crates/kdgame/tests/unit/oracle_m8_grid.rs`.
"""

from __future__ import annotations

import struct
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

from emu_oracle import SCRATCH_BASE, Emulator  # noqa: E402

GOLD_DIR = Path(__file__).resolve().parent.parent / "crates/kdgame/oracle/gold"

# -- раскладка поддельных объектов в SCRATCH ------------------------------------------------
GRID = SCRATCH_BASE + 0x0000
GEOM = SCRATCH_BASE + 0x0100  # то, что возвращает виртуальный геттер [vtable+0x54]
HOLDER = SCRATCH_BASE + 0x0200  # [grid+0x3C]; читается `mov eax,[ecx]` ДО заглушки
VTABLE = SCRATCH_BASE + 0x0300
OUT = SCRATCH_BASE + 0x0400  # выходная пара (x, y) у sub_485EE0
WIDGET = SCRATCH_BASE + 0x0500  # то, что возвращает геттер в конструкторе

#: Внешний вектор: массив 12-байтных строк. Четыре слота ВПЕРЕДИ и четыре ПОЗАДИ нужны только
#: затем, чтобы заливка с `y` за краем не уронила эмулятор: `sub_486080` границ не проверяет
#: вовсе и честно пишет мимо. Все они смотрят в отдельную строку-помойку, содержимое которой в
#: таблицу не попадает.
ROWS_ARRAY = SCRATCH_BASE + 0x1000
ROWS_PAD = 4
ROW_STRIDE = 12

#: Данные строк: 0x100 байт на строку, из них первые 0x40 — подкладка под `x < 0`.
DATA_BASE = SCRATCH_BASE + 0x2000
DATA_STRIDE = 0x100
DATA_PAD = 0x40
SCRAP_ROW = SCRATCH_BASE + 0x3000

# -- G1: пиксель -> ячейка -------------------------------------------------------------------
#
# 0x485EE0 __thiscall (Point *out, int mx, int my), ret 0xC. `this` в ecx.
#   0x485EEE / 0x485EF9 / 0x485F04 / 0x485F12  call [eax+0x54]  <- ОДИН И ТОТ ЖЕ геттер
#   0x485F21  imul 0x66666667 / sar edx,2 / shr ecx,31 / add ecx,edx   <- /10 к нулю
#   0x485F32  mov [esi], ecx        (x)
#   0x485F4F  mov [esi+4], ecx      (y)
PIXEL_TO_CELL = (0x485EE0, 0x485F52)
GETTER_CALLS = {0x485EEE: 0x485EF1, 0x485EF9: 0x485EFC, 0x485F04: 0x485F07, 0x485F12: 0x485F15}

GEOM_LEFT = 0x10
GEOM_TOP = 0x14
GEOM_ABS_X = 0x24
GEOM_ABS_Y = 0x28

#: Шипнутые слоты `Scripts/interface/InventorySlots.txt` + `TradeSlots.txt`: (имя, x, y, w, h).
SHIPPED_SLOTS = [
    ("S_TRADE", 111, 245, 22, 14),
    ("S_GROUND", 410, 430, 27, 13),
    ("S_BACKPACK", 420, 309, 29, 10),
    ("S_KNEE_LEFT", 430, 265, 4, 4),
    ("S_KNEE_RIGHT", 500, 265, 4, 4),
    ("S_HANDS", 430, 220, 16, 4),
    ("S_BODY", 450, 122, 6, 7),
    ("S_IMPLANT", 405, 120, 2, 16),
    ("S_HEAD", 462, 91, 4, 3),
]

#: Мышь. Отрицательные и «на единицу не доходящие» обязательны: ровно там трункация к нулю
#: расходится с округлением вниз.
MOUSE = [-40, -11, -10, -9, -1, 0, 1, 9, 10, 11, 19, 20, 199, 200, 799, 840]

#: Абсолютный сдвиг виджета (поля +0x24/+0x28 геттера).
ABS = [0, 13, -13, 200, -200]


def _self_check(emu: Emulator) -> None:
    """Не тот образ — выйти с ошибкой, а не снять правдоподобную чушь."""
    probes = [
        (0x485EE0, "558bec51", "пролог sub_485EE0"),
        (0x485F21, "b867666666", "магическая константа /10 в sub_485EE0"),
        (0x485F26, "f7e9c1fa028bcac1e91f03ca", "трункация к нулю (imul/sar/shr/add)"),
        (0x4854CE, "833c9902", "cmp dword [ecx+ebx*4], 2 в sub_485470"),
        (0x4854D4, "0f95c0", "setne al -- сравнение ТОЛЬКО с двойкой"),
        (0x4860BA, "891c91", "mov [ecx+edx*4], ebx -- запись ячейки в sub_486080"),
        (0x486129, "8d049b8d0446", "lea [ebx+ebx*4] / lea [esi+eax*2] -- «десять» региона"),
        (0x486143, "e878470300", "call 0x4BA8C0 -- сеттер региона"),
    ]
    for address, expected, what in probes:
        actual = bytes(emu.uc.mem_read(address, len(expected) // 2)).hex()
        if actual != expected:
            raise SystemExit(f"[{address:#x}] {actual} != {expected} ({what})")
        print(f"  [{address:#x}] {expected} -- {what}")


def _install_getter_stubs(emu: Emulator) -> None:
    """Четыре `call [eax+0x54]` в `sub_485EE0` -> адрес поддельной геометрии в eax."""

    def make(resume: int):
        def stub(machine: Emulator) -> int:
            machine.set_reg("eax", GEOM)
            return resume

        return stub

    for call, resume in GETTER_CALLS.items():
        emu.stub(call, make(resume))
    emu.set_i32(GRID + 0x3C, HOLDER)
    emu.set_i32(HOLDER, VTABLE)  # `mov eax,[ecx]` исполняется ДО заглушки


def _set_geometry(emu: Emulator, left: int, top: int, abs_x: int, abs_y: int) -> None:
    emu.set_i32(GEOM + GEOM_LEFT, left)
    emu.set_i32(GEOM + GEOM_TOP, top)
    emu.set_i32(GEOM + GEOM_ABS_X, abs_x)
    emu.set_i32(GEOM + GEOM_ABS_Y, abs_y)


def _pixel_to_cell(emu: Emulator, mx: int, my: int) -> tuple[int, int]:
    emu.run(
        start=PIXEL_TO_CELL[0],
        stop=PIXEL_TO_CELL[1],
        stack=[OUT, mx, my],
        regs={"ecx": GRID},
        own_prologue=True,
        ret="eax",
    )
    return emu.get_i32(OUT), emu.get_i32(OUT + 4)


def pixel_to_cell_rows(emu: Emulator) -> list[tuple[str, ...]]:
    _install_getter_stubs(emu)
    rows = []
    for _, left, top, _, _ in SHIPPED_SLOTS:
        for shift in ABS:
            _set_geometry(emu, left, top, shift, shift)
            for mx in MOUSE:
                for my in MOUSE:
                    cell_x, cell_y = _pixel_to_cell(emu, mx, my)
                    rows.append(
                        (
                            str(mx),
                            str(my),
                            str(left),
                            str(top),
                            str(shift),
                            str(shift),
                            str(cell_x),
                            str(cell_y),
                        )
                    )
    return rows


# -- поддельный vector<vector<int>> ----------------------------------------------------------

BACKPACK_COLUMNS = 29
BACKPACK_ROWS = 10

#: Заливки, которыми строится сетка рюкзака перед съёмом G2. Первая — шипнутая колонка
#: `always_busy` (`0,0,21,6`), остальные три раскрашивают остаток тремя РАЗНЫМИ значениями,
#: чтобы «занято предметом» (1) и «занято навсегда» (2) нельзя было спутать.
BACKPACK_FILLS = [
    (0, 0, 21, 6, 2),
    (23, 0, 26, 3, 1),
    (26, 3, 29, 6, 0),
    (5, 7, 9, 9, 2),
    (10, 7, 14, 9, 1),
]


def _row_data(index: int) -> int:
    return DATA_BASE + index * DATA_STRIDE + DATA_PAD


def _build_grid(emu: Emulator, columns: int, height: int) -> None:
    """Разложить `vector<vector<int>>` размера `height × columns` и обнулить ячейки."""
    begin = ROWS_ARRAY + ROWS_PAD * ROW_STRIDE
    emu.set_i32(GRID + 0x14, begin)
    emu.set_i32(GRID + 0x18, begin + ROW_STRIDE * height)
    emu.set_i32(GRID + 0x1C, begin + ROW_STRIDE * height)
    emu.uc.mem_write(SCRAP_ROW, b"\0" * DATA_STRIDE)
    for slot in range(-ROWS_PAD, height + ROWS_PAD):
        record = begin + ROW_STRIDE * slot
        if 0 <= slot < height:
            data = _row_data(slot)
            emu.uc.mem_write(data - DATA_PAD, b"\0" * DATA_STRIDE)
        else:
            # Строка-помойка: только чтобы запись за краем не уронила эмулятор.
            data = SCRAP_ROW + DATA_PAD
        emu.set_i32(record + 0, data)
        emu.set_i32(record + 4, data + 4 * columns)
        emu.set_i32(record + 8, data + 4 * columns)


def _dump_grid(emu: Emulator, columns: int, height: int) -> str:
    out = []
    for y in range(height):
        raw = bytes(emu.uc.mem_read(_row_data(y), 4 * columns))
        for x in range(columns):
            value = struct.unpack_from("<i", raw, 4 * x)[0]
            out.append(str(value) if 0 <= value <= 9 else f"[{value}]")
    return "".join(out)


# -- G3: заливка прямоугольника --------------------------------------------------------------
#
# 0x486080 __thiscall (int x0, int y0, int x1, int y1, int value), ret 0x14.
# Внешний цикл по x (edx), внутренний по строкам (ecx); ячейка -- rows[y][x]. Границ НЕ ПРОВЕРЯЕТ.
FILL_RECT = (0x486080, 0x4860D5)


def _fill(emu: Emulator, x0: int, y0: int, x1: int, y1: int, value: int) -> None:
    emu.run(
        start=FILL_RECT[0],
        stop=FILL_RECT[1],
        stack=[x0, y0, x1, y1, value],
        regs={"ecx": GRID},
        own_prologue=True,
        ret="eax",
    )


#: Прямоугольники: шипнутый, вырожденные, инвертированные и вылезающие за все четыре края.
FILL_PROBES = [
    (0, 0, 21, 6),
    (0, 0, 29, 10),
    (3, 3, 4, 4),
    (5, 5, 5, 8),  # вырожденный по x
    (5, 5, 8, 5),  # вырожденный по y
    (7, 7, 7, 7),  # вырожденный по обоим
    (10, 2, 4, 5),  # инвертированный по x
    (2, 7, 6, 3),  # инвертированный по y
    (10, 6, 4, 2),  # инвертированный по обоим
    (-2, -2, 2, 2),  # за левый верхний край
    (-1, 3, 3, 6),  # за левый край
    (27, 8, 31, 12),  # за правый нижний край
    (25, 9, 32, 10),  # за правый край
    (-3, -3, 33, 14),  # шире сетки со всех сторон
    (28, 9, 29, 10),  # ровно последняя ячейка
]

FILL_VALUES = [0, 1, 2]


def fill_rect_rows(emu: Emulator) -> list[tuple[str, ...]]:
    rows = []
    for x0, y0, x1, y1 in FILL_PROBES:
        for value in FILL_VALUES:
            _build_grid(emu, BACKPACK_COLUMNS, BACKPACK_ROWS)
            _fill(emu, 0, 0, 21, 6, 2)  # шипнутая колонка always_busy
            _fill(emu, x0, y0, x1, y1, value)
            rows.append(
                (
                    str(x0),
                    str(y0),
                    str(x1),
                    str(y1),
                    str(value),
                    _dump_grid(emu, BACKPACK_COLUMNS, BACKPACK_ROWS),
                )
            )
    return rows


# -- G2: пригодна ли ячейка ------------------------------------------------------------------
#
# 0x485470 __thiscall (int mx, int my), ret 8. Внутри -- НАСТОЯЩИЙ call 0x485EE0.
#   0x485490  test ebx,ebx; js  -> отказ            (cell_x < 0)
#   0x48549F  cmp ebx, (row0.end-row0.begin)>>2; jae -> отказ
#   0x4854A6  test esi,esi; js  -> отказ            (cell_y < 0)
#   0x4854C2  cmp esi, (rows.end-rows.begin)/12; jae -> отказ
#   0x4854CE  cmp dword [row_y + 4*cell_x], 2; setne al
CELL_IS_OPEN = (0x485470, 0x4854E9)

#: Сдвиг ВНУТРИ ячейки. `9` — та самая точка, где деление к нулю расходится с округлением вниз:
#: пиксель левее слота на 1 даёт ячейку `0`, а не `-1`.
IN_CELL = [0, 5, 9]


def cell_is_open_rows(emu: Emulator) -> list[tuple[str, ...]]:
    _install_getter_stubs(emu)
    left, top = 420, 309  # S_BACKPACK
    _set_geometry(emu, left, top, 0, 0)
    _build_grid(emu, BACKPACK_COLUMNS, BACKPACK_ROWS)
    for x0, y0, x1, y1, value in BACKPACK_FILLS:
        _fill(emu, x0, y0, x1, y1, value)

    rows = []
    for cell_x in range(-2, BACKPACK_COLUMNS + 3):
        for cell_y in range(-2, BACKPACK_ROWS + 3):
            for inside in IN_CELL:
                mx = left + 10 * cell_x + inside
                my = top + 10 * cell_y + inside
                value = emu.run(
                    start=CELL_IS_OPEN[0],
                    stop=CELL_IS_OPEN[1],
                    stack=[mx, my],
                    regs={"ecx": GRID},
                    own_prologue=True,
                    ret="eax",
                )
                rows.append((str(mx), str(my), str(value & 0xFF)))
    return rows


# -- G4: конструктор и регион ------------------------------------------------------------------
#
# 0x4860E0 __thiscall (int x, int y, int width, int height), ret 0x10.
#   0x486119..0x486122  [this+4]=x, [this+0xC]=width, [this+8]=y, [this+0x10]=height
#   0x486129  lea eax,[ebx+ebx*4]; lea eax,[esi+eax*2]   -> bottom = y + 10*height
#   0x486133  lea eax,[eax+eax*4]; lea eax,[edx+eax*2]   -> right  = x + 10*width
#   0x48613E  call [eax+0x54]  <- геттер виджета. ЗАГЛУШКА.
#   0x486143  call 0x4BA8C0    <- сеттер региона(x, y, right, bottom). ЗАГЛУШКА, она же выход.
#   0x486148  <- СТОП: дальше начинается vector<vector<int>>, который в эмулятор не идёт
GRID_CTOR = (0x4860E0, 0x486148)
WIDGET_CALL = 0x48613E
WIDGET_RESUME = 0x486141
REGION_SETTER = 0x4BA8C0

#: Размеры: девять шипнутых строк плюс вырожденные и отрицательные.
CTOR_PROBES = [(x, y, w, h) for _, x, y, w, h in SHIPPED_SLOTS] + [
    (420, 309, 0, 10),
    (420, 309, 29, 0),
    (420, 309, 0, 0),
    (0, 0, 1, 1),
    (0, 0, -1, -1),
    (100, 100, -3, 5),
    (100, 100, 5, -3),
    (-5, -7, 3, 4),
    (-5, -7, -3, -4),
]


def ctor_rows(emu: Emulator) -> list[tuple[str, ...]]:
    state: dict[str, tuple[int, int, int, int] | None] = {"region": None}

    def widget_stub(machine: Emulator) -> int:
        machine.set_reg("eax", WIDGET)
        return WIDGET_RESUME

    def region_stub(machine: Emulator) -> int:
        # Вход в `sub_4BA8C0`: [esp] = адрес возврата, [esp+4..0x10] = (x, y, right, bottom).
        ret_address = machine.read_stack(0)
        packed = [machine.read_stack(4 + 4 * index) for index in range(4)]
        state["region"] = tuple(
            struct.unpack("<i", struct.pack("<I", word))[0] for word in packed
        )
        machine.set_reg("esp", machine.reg("esp") + 4 + 0x10)  # ret 0x10
        return ret_address

    emu.stub(WIDGET_CALL, widget_stub)
    emu.stub(REGION_SETTER, region_stub)
    emu.set_i32(GRID + 0x3C, HOLDER)
    emu.set_i32(HOLDER, VTABLE)

    rows = []
    for x, y, width, height in CTOR_PROBES:
        for field in (0x04, 0x08, 0x0C, 0x10):
            emu.set_i32(GRID + field, 0x7FFF_BEEF)
        state["region"] = None
        emu.run(
            start=GRID_CTOR[0],
            stop=GRID_CTOR[1],
            stack=[x, y, width, height],
            regs={"ecx": GRID},
            own_prologue=True,
            ret="eax",
        )
        region = state["region"]
        if region is None:
            raise SystemExit(f"регион не записан для ({x}, {y}, {width}, {height})")
        rows.append(
            (
                str(x),
                str(y),
                str(width),
                str(height),
                str(emu.get_i32(GRID + 0x04)),
                str(emu.get_i32(GRID + 0x08)),
                str(emu.get_i32(GRID + 0x0C)),
                str(emu.get_i32(GRID + 0x10)),
                *(str(value) for value in region),
            )
        )
    return rows


TABLES = [
    (
        "grid_pixel_to_cell.tsv",
        ("mouse_x", "mouse_y", "left", "top", "abs_x", "abs_y", "cell_x", "cell_y"),
        pixel_to_cell_rows,
    ),
    (
        "grid_fill_rect.tsv",
        ("x0", "y0", "x1", "y1", "value", "grid"),
        fill_rect_rows,
    ),
    ("grid_cell_is_open.tsv", ("mouse_x", "mouse_y", "open"), cell_is_open_rows),
    (
        "grid_ctor_region.tsv",
        (
            "x",
            "y",
            "width",
            "height",
            "field_04",
            "field_08",
            "field_0c",
            "field_10",
            "region_left",
            "region_top",
            "region_right",
            "region_bottom",
        ),
        ctor_rows,
    ),
]


def main() -> int:
    emu = Emulator()
    emu.uc.mem_map(0, 0x1000)  # пролог sub_4860E0 строит кадр SEH через fs:[0]
    _self_check(emu)
    GOLD_DIR.mkdir(parents=True, exist_ok=True)
    for filename, header, produce in TABLES:
        rows = produce(emu)
        path = GOLD_DIR / filename
        with path.open("w", encoding="utf-8") as handle:
            handle.write(
                "# снято ИСПОЛНЕНИЕМ байтов kdgame.exe -- tools/gen_gold_m8_grid.py\n"
            )
            handle.write("\t".join(header) + "\n")
            for row in rows:
                handle.write("\t".join(row) + "\n")
        print(f"{path.name}: {len(rows)} строк")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
