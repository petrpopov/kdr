#!/usr/bin/env python3
"""Снять золотые таблицы вехи M8 (виджет-движок, ЛОГИКА), ИСПОЛНИВ код оригинала.

Три таблицы:

* `interface_region_build.tsv` / `interface_polygon_hit.tsv` — `sub_4763E0` строит регион из
  двух точек (это ЧЕТЫРЁХУГОЛЬНИК, а не «прямоугольник как четыре числа»), `sub_48A8A0` — из
  N точек, а `sub_466190` считает попадание курсора: even-odd ray-crossing с ЦЕЛОЧИСЛЕННЫМ
  знаковым делением (`cdq; idiv`). Именно деление и делает таблицу нужной: `float` или
  «деление с округлением вниз» сдвинут граничные пиксели, и тест этого не увидит.
* `text_wrap_line.tsv` — `sub_4C0980`, перенос ОДНОЙ строки: жадный набор, откат `j += -1-len`,
  беззнаковое сравнение накопителя, растяжка `wide`. Внутри исполняются настоящие
  `sub_4C0BA0` (токенайзер), `sub_4B9D80` и `sub_4B9DC0` (метрики шрифта).
* `text_paragraph.tsv` — `sub_4C0C50`, абзац целиком: `line.x` по halign (сдвиг БЕЗЗНАКОВЫЙ),
  обнуление растяжки вне `wide`, `i += consumed + 1`, высота и `y_offset` по valign.

    .venv-emu/bin/python tools/gen_gold_m8_text.py

Читает таблицы `crates/kdgame/tests/unit/oracle_m8_text.rs`.

## Шрифт в этих прогонах — СИНТЕТИЧЕСКИЙ, и это осознанно

`sub_4C0980` меряет слово настоящим `sub_4B9DC0`, которому нужен объект шрифта в памяти
(`+0xC` высота строки, `+0x1010 + 12*код` три метрики). Класть туда шипнутый `.mlf` значило бы
привязать дифф-тест к игровым данным, которых нет в репозитории. Вместо этого метрики задаются
ПРАВИЛОМ от кода байта (см. `synthetic_font`), и ровно то же правило собирает
`oracle_m8_text.rs`. Доказывается при этом АЛГОРИТМ (перенос, откат, растяжка, беззнаковые
сравнения), а метрики шрифта — вход; сам разбор `.mlf` уже доказан `tests/model_font.rs`.

## Чего в этих функциях эмулятор НЕ исполняет

`sub_4C0980` и `sub_4C0C50` целиком построены на STLport: `std::string` и `std::vector` ходят
через IAT, импортов в образе нет. Подменены ровно эти вызовы (ctor/erase/size/c_str/assign/
dtor/push_back, `operator new`, `uninitialized_copy`), каждый — буквальным поведением, а не
«похожим»: содержимое слов ведётся теневым словарём в Python и читается обратно, чтобы в
таблице стояли настоящие слова, а не только их число. Вся арифметика — накопитель, откат,
деления, сдвиги, сравнения — исполняется байтами оригинала.

Обе функции ставят кадр SEH (`mov eax, fs:[0]` / `mov fs:[0], eax`). Сегмент FS в x86-32 у
Unicorn нулевой, поэтому `fs:[0]` — это линейный адрес `0`; вместо того чтобы пропускать пролог,
харнесс просто ОТОБРАЖАЕТ нулевую страницу, и обе функции исполняются целиком, со своего
`push ebp`. Цепочка обработчиков там никого не интересует: исключений в этих прогонах нет.

`sub_4C0C50` останавливается на `0x4C0E5E` — сразу после того, как записаны и `total_height`, и
`y_offset`. Дальше идёт только разрушение ЛОКАЛЬНОЙ строки-черновика, к результату отношения не
имеющее.
"""

from __future__ import annotations

import struct
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

from emu_oracle import SCRATCH_BASE, Emulator  # noqa: E402

GOLD_DIR = Path(__file__).resolve().parent.parent / "crates/kdgame/oracle/gold"

# -- раскладка поддельной памяти ---------------------------------------------------------
FONT = SCRATCH_BASE + 0x0000  # 0x1C10 байт: +0xC высота строки, +0x1010 метрики
REGION = SCRATCH_BASE + 0x2000  # VRegion: +4 точки, +8..+0x14 bbox, +0x18 число точек
POINTS_IN = SCRATCH_BASE + 0x2100  # исходный массив точек для sub_48A8A0
LINE = SCRATCH_BASE + 0x3000  # запись строки, 28 байт
LINE_WORDS = SCRATCH_BASE + 0x3100  # ёмкость вектора слов: 64 * 12 байт
PARAGRAPH = SCRATCH_BASE + 0x5000  # абзац: +4 halign, +8 valign, +0xC h, +0x10 dy, +0x14 вектор
PARA_LINES = SCRATCH_BASE + 0x5100  # ёмкость вектора строк: 64 * 28 байт
TEXT = SCRATCH_BASE + 0x7000  # сам текст, C-строка
HEAP = SCRATCH_BASE + 0x9000  # бамп-аллокатор для c_str и operator new

WORD_CAPACITY = 64
LINE_CAPACITY = 64

#: Правило синтетических метрик. `oracle_m8_text.rs` собирает ровно это.
LINE_HEIGHT = 13


def glyph_metrics(code: int) -> tuple[int, int, int]:
    """(left, ink, right) — сумма и есть шаг пера `sub_4B9D80`."""
    return code % 3, 2 + code % 7, code % 2


class Heap:
    """Бамп-аллокатор поверх SCRATCH. Освобождения нет — прогон живёт микросекунды."""

    def __init__(self) -> None:
        self.next = HEAP

    def reset(self) -> None:
        self.next = HEAP

    def take(self, size: int) -> int:
        address = self.next
        self.next += (size + 15) & ~15
        return address


class Strings:
    """Теневые `std::string`: адрес объекта -> байты. Подмена IAT ведёт только их."""

    def __init__(self) -> None:
        self.by_address: dict[int, bytearray] = {}

    def get(self, address: int) -> bytearray:
        return self.by_address.setdefault(address, bytearray())


def install_stl_stubs(emu: Emulator, heap: Heap, strings: Strings) -> None:
    """Подменить каждый вызов STLport через IAT в `sub_4C0980` / `sub_4C0BA0` / `sub_4C0C50`.

    Продолжение возвращается сразу за `call`; аргументы, которые чистит вызываемый (thiscall),
    снимаются здесь же.
    """

    def pop(count: int) -> None:
        emu.set_reg("esp", emu.reg("esp") + 4 * count)

    # --- sub_4C0980 -------------------------------------------------------------------
    def ctor(_emu: Emulator) -> int:  # 0x4C09BD: string()
        strings.by_address[emu.reg("ecx")] = bytearray()
        return 0x4C09C3

    def clear_words(_emu: Emulator) -> int:  # 0x4C09CF: words.clear()
        line = emu.reg("ecx")
        emu.set_i32(line + 4, emu.get_i32(line))
        return 0x4C09D4

    def erase(_emu: Emulator) -> int:  # 0x4C0A13: word.erase()
        strings.by_address[emu.reg("ecx")] = bytearray()
        return 0x4C0A19

    def size_at(address: int, resume: int):
        def handler(_emu: Emulator) -> int:
            emu.set_reg("eax", len(strings.get(emu.reg("ecx"))))
            return resume

        emu.stub(address, handler)

    def c_str(_emu: Emulator) -> int:  # 0x4C0A41
        data = bytes(strings.get(emu.reg("ecx"))) + b"\0"
        address = heap.take(len(data))
        emu.uc.mem_write(address, data)
        emu.set_reg("eax", address)
        return 0x4C0A47

    def assign_at(address: int, resume: int):
        def handler(_emu: Emulator) -> int:
            destination = emu.reg("ecx")
            source = emu.read_stack(0)
            strings.by_address[destination] = bytearray(strings.get(source))
            pop(1)
            emu.set_reg("eax", destination)
            return resume

        emu.stub(address, handler)

    def dtor(_emu: Emulator) -> int:  # 0x4C0B83: word.~string()
        return 0x4C0B89

    def insert_word_at(address: int, resume: int):
        """`vector<string>::insert(end, word)` — медленный путь, когда ёмкости не хватило.

        Нужен не только «на всякий случай»: `sub_4C0C50` каждый раз отдаёт `sub_4C0980` СВОЮ
        локальную строку с пустым вектором (`0x4C0C7D` обнуляет все три указателя), поэтому
        первое же слово каждой строки абзаца идёт именно сюда.
        """

        def handler(_emu: Emulator) -> int:
            vector = emu.reg("ecx")
            value = emu.read_stack(4)
            begin = emu.get_i32(vector)
            end = emu.get_i32(vector + 4)
            capacity = emu.get_i32(vector + 8)
            if end == capacity:
                size = (end - begin) // 12 if begin else 0
                grown = max(2 * size, 1)
                fresh = heap.take(12 * grown)
                for index in range(size):
                    strings.by_address[fresh + 12 * index] = bytearray(
                        strings.get(begin + 12 * index)
                    )
                begin, end = fresh, fresh + 12 * size
                emu.set_i32(vector, begin)
                emu.set_i32(vector + 8, fresh + 12 * grown)
            strings.by_address[end] = bytearray(strings.get(value))
            emu.set_i32(vector + 4, end + 12)
            pop(5)
            return resume

        emu.stub(address, handler)

    emu.stub(0x4C09BD, ctor)
    emu.stub(0x4C09CF, clear_words)
    emu.stub(0x4C0A13, erase)
    size_at(0x4C0A30, 0x4C0A36)
    emu.stub(0x4C0A41, c_str)
    assign_at(0x4C0A7F, 0x4C0A85)
    size_at(0x4C0ABA, 0x4C0AC0)
    size_at(0x4C0AF0, 0x4C0AF6)
    assign_at(0x4C0B14, 0x4C0B1A)
    emu.stub(0x4C0B83, dtor)
    insert_word_at(0x4C0A9E, 0x4C0AA3)
    insert_word_at(0x4C0B2F, 0x4C0B34)  # NB: `call`, а не `mov ecx, esi` перед ним

    # --- sub_4C0BA0: word += ch -------------------------------------------------------
    def push_back_at(address: int, resume: int):
        def handler(_emu: Emulator) -> int:
            strings.get(emu.reg("ecx")).append(emu.read_stack(0) & 0xFF)
            pop(1)
            return resume

        emu.stub(address, handler)

    push_back_at(0x4C0BE5, 0x4C0BEB)
    push_back_at(0x4C0C1E, 0x4C0C24)

    # --- sub_4C0C50 -------------------------------------------------------------------
    def clear_lines(_emu: Emulator) -> int:  # 0x4C0CDB: lines.erase(begin, end)
        emu.set_reg("esp", emu.reg("esp"))  # аргументы чистит вызывающий (add esp, 0x20)
        return 0x4C0CE0

    def operator_new(_emu: Emulator) -> int:  # 0x4C0D93: место под слова строки
        emu.set_reg("eax", heap.take(emu.read_stack(0)))
        return 0x4C0D99

    def copy_words(_emu: Emulator) -> int:  # 0x4C0DBF: uninitialized_copy(first,last,dest)
        first = emu.read_stack(0)
        last = emu.read_stack(4)
        destination = emu.read_stack(8)
        offset = 0
        while first + offset < last:
            strings.by_address[destination + offset] = bytearray(
                strings.get(first + offset)
            )
            offset += 12
        emu.set_reg("eax", destination + offset)
        return 0x4C0DC4

    def grow_lines(_emu: Emulator) -> int:  # 0x4C0DFC
        raise RuntimeError("вектор строк переполнился: подними LINE_CAPACITY")

    emu.stub(0x4C0CDB, clear_lines)
    emu.stub(0x4C0D93, operator_new)
    emu.stub(0x4C0DBF, copy_words)
    emu.stub(0x4C0DFE, grow_lines)


def write_font(emu: Emulator) -> None:
    """Разложить синтетический шрифт там, где его ждут `sub_4B9D80` / `sub_4B9DC0`."""
    emu.uc.mem_write(FONT, b"\0" * 0x1C10)
    emu.set_i32(FONT + 0xC, LINE_HEIGHT)
    for code in range(256):
        left, ink, right = glyph_metrics(code)
        base = FONT + 0x1010 + 12 * code
        emu.set_i32(base + 0, left)
        emu.set_i32(base + 4, ink)
        emu.set_i32(base + 8, right)


# =========================================================================================
# 1. регион и попадание в него
# =========================================================================================

REGION_STUB_HEAP = {"next": 0}


def build_region(emu: Emulator, heap: Heap, points: list[tuple[int, int]]) -> None:
    """Собрать VRegion теми же функциями, что и загрузчик: 2 точки -> `sub_4763E0`,
    иначе -> `sub_48A8A0`."""
    emu.uc.mem_write(REGION, b"\0" * 0x20)

    if len(points) == 2:
        # sub_4763E0(this, x0, y0, x1, y1) -- ret 0x10, thiscall. Единственный `call` внутри
        # (кроме free, который пропускается нулевым указателем) -- operator new.
        def malloc(_emu: Emulator) -> int:
            emu.set_reg("eax", heap.take(emu.read_stack(0)))
            return 0x476427

        emu.stub(0x476422, malloc)
        emu.run(
            start=0x4763E0,
            stop=0x4764C0,
            regs={"ecx": REGION},
            stack=[points[0][0], points[0][1], points[1][0], points[1][1]],
            own_prologue=True,
        )
        return

    packed = b"".join(struct.pack("<ii", x, y) for x, y in points)
    emu.uc.mem_write(POINTS_IN, packed)

    def malloc(_emu: Emulator) -> int:
        emu.set_reg("eax", heap.take(emu.read_stack(0)))
        return 0x48A8E0

    def memcpy(_emu: Emulator) -> int:
        destination = emu.read_stack(0)
        source = emu.read_stack(4)
        length = emu.read_stack(8)
        emu.uc.mem_write(destination, bytes(emu.uc.mem_read(source, length)))
        emu.set_reg("eax", destination)
        return 0x48A921

    emu.stub(0x48A8DB, malloc)
    emu.stub(0x48A91C, memcpy)
    emu.run(
        start=0x48A8A0,
        stop=0x48A940,
        regs={"ecx": REGION},
        stack=[POINTS_IN, len(points)],
        own_prologue=True,
    )


def region_fields(emu: Emulator) -> tuple[int, int, int, int, int]:
    return (
        emu.get_i32(REGION + 8),
        emu.get_i32(REGION + 0xC),
        emu.get_i32(REGION + 0x10),
        emu.get_i32(REGION + 0x14),
        emu.get_i32(REGION + 0x18),
    )


def region_points(emu: Emulator) -> list[tuple[int, int]]:
    array = emu.get_i32(REGION + 4)
    count = emu.get_i32(REGION + 0x18)
    raw = bytes(emu.uc.mem_read(array, 8 * count))
    return [struct.unpack_from("<ii", raw, 8 * index) for index in range(count)]


def hit(emu: Emulator, x: int, y: int) -> int:
    value = emu.run(
        start=0x466190,
        stop=0x466260,
        regs={"ecx": REGION},
        stack=[x, y],
        own_prologue=True,
    )
    return value & 0xFF


#: Формы, по которым снимается таблица. Первые две — шипнутые: семиугольная рама HUD
#: (`GameScreen/metal`) и пятиугольная стрелка журнала (`JournalScreen/up`).
SHAPES: list[tuple[str, list[tuple[int, int]]]] = [
    ("rect", [(0, 0), (10, 10)]),
    ("rect_offset", [(55, 78), (417, 366)]),
    ("rect_inverted", [(10, 10), (0, 0)]),
    (
        "gamescreen_metal",
        [(0, 13), (48, 317), (92, 317), (153, 351), (355, 351), (355, 480), (0, 480)],
    ),
    ("journal_up", [(628, 88), (643, 73), (658, 88), (651, 88), (636, 88)]),
    # Невыпуклая «звезда»: единственная форма, на которой even-odd отличается от
    # «внутри выпуклой оболочки».
    ("concave_c", [(0, 0), (30, 0), (30, 10), (10, 10), (10, 20), (30, 20), (30, 30), (0, 30)]),
    # Самопересекающаяся: even-odd оставляет середину СНАРУЖИ.
    ("bowtie", [(0, 0), (20, 20), (20, 0), (0, 20)]),
    ("triangle", [(0, 0), (20, 0), (0, 20)]),
]


def probe_points(points: list[tuple[int, int]]) -> list[tuple[int, int]]:
    """Сетка проб: все вершины, середины рёбер и решётка по bbox с выходом за края."""
    xs = [x for x, _ in points]
    ys = [y for _, y in points]
    left, right, top, bottom = min(xs), max(xs), min(ys), max(ys)
    probes: set[tuple[int, int]] = set()
    for index, (x, y) in enumerate(points):
        probes.add((x, y))
        nx, ny = points[(index + 1) % len(points)]
        probes.add(((x + nx) // 2, (y + ny) // 2))
    width = max(right - left, 1)
    height = max(bottom - top, 1)
    for step_x in range(-1, 8):
        for step_y in range(-1, 8):
            probes.add((left + width * step_x // 6, top + height * step_y // 6))
    return sorted(probes)


def table_regions(emu: Emulator, heap: Heap) -> tuple[list[str], list[str]]:
    build_rows = ["# снято ИСПОЛНЕНИЕМ байтов kdgame.exe -- tools/gen_gold_m8_text.py"]
    build_rows.append("shape\tsource_points\tpoints\tleft\ttop\tright\tbottom\tcount")
    hit_rows = ["# снято ИСПОЛНЕНИЕМ байтов kdgame.exe -- tools/gen_gold_m8_text.py"]
    hit_rows.append("shape\tsource_points\tx\ty\tinside")

    for name, points in SHAPES:
        heap.reset()
        build_region(emu, heap, points)
        left, top, right, bottom, count = region_fields(emu)
        source = ",".join(f"{x},{y}" for x, y in points)
        built = ",".join(f"{x},{y}" for x, y in region_points(emu))
        build_rows.append(
            f"{name}\t{source}\t{built}\t{left}\t{top}\t{right}\t{bottom}\t{count}"
        )
        for x, y in probe_points(points):
            hit_rows.append(f"{name}\t{source}\t{x}\t{y}\t{hit(emu, x, y)}")
    return build_rows, hit_rows


# =========================================================================================
# 2. перенос строки и абзац
# =========================================================================================

#: Тексты подобраны так, чтобы накрыть КАЖДУЮ ветку `sub_4C0980`: обычный перенос, слово шире
#: бокса, двойной пробел (ведущий пробел попадает ВНУТРЬ слова), перевод строки, таб, пустая
#: строка, строка из одних пробелов, текст ровно по ширине.
SAMPLES = [
    "one two three four five",
    "aaaaaaaaaaaaaaaa bb",
    "a  b",
    "first\nsecond",
    "a\tb c",
    "",
    "   ",
    "\n",
    "a\n\nb",
    "Loris Bumpo",
    "the quick brown fox jumps over the lazy dog",
    "x",
]
WIDTHS = [0, 1, 10, 25, 50, 100, 400]
TAB_SIZES = [0, 4]


def write_text(emu: Emulator, text: str) -> None:
    raw = text.encode("cp1251") + b"\0"
    emu.uc.mem_write(TEXT, b"\0" * 0x400)
    emu.uc.mem_write(TEXT, raw)


def reset_line(emu: Emulator) -> None:
    emu.uc.mem_write(LINE, b"\0" * 28)
    emu.set_i32(LINE + 0, LINE_WORDS)
    emu.set_i32(LINE + 4, LINE_WORDS)
    emu.set_i32(LINE + 8, LINE_WORDS + 12 * WORD_CAPACITY)


def line_words(emu: Emulator, strings: Strings) -> list[str]:
    begin = emu.get_i32(LINE + 0)
    end = emu.get_i32(LINE + 4)
    return [
        bytes(strings.get(address)).decode("cp1251")
        for address in range(begin, end, 12)
    ]


def wrap_line(
    emu: Emulator, strings: Strings, text: str, width: int, tab: int
) -> tuple[int, list[str], int, int, int, int]:
    strings.by_address.clear()
    write_text(emu, text)
    reset_line(emu)
    emu.uc.mem_write(PARAGRAPH, b"\0" * 0x40)
    emu.set_i32(PARAGRAPH + 0x20, tab)
    used = emu.run(
        start=0x4C0980,
        stop=0x4C0B9F,
        regs={"ecx": PARAGRAPH},
        stack=[TEXT, FONT, width, LINE],
        own_prologue=True,
    )
    return (
        used,
        line_words(emu, strings),
        emu.get_i32(LINE + 0xC),
        emu.get_i32(LINE + 0x10),
        emu.get_i32(LINE + 0x14),
        emu.uc.mem_read(LINE + 0x18, 1)[0],
    )


def table_wrap(emu: Emulator, strings: Strings) -> list[str]:
    rows = ["# снято ИСПОЛНЕНИЕМ байтов kdgame.exe -- tools/gen_gold_m8_text.py"]
    rows.append("text\twidth\ttab\tused\twords\textra\tx\tline_width\teol")
    for text in SAMPLES:
        for width in WIDTHS:
            for tab in TAB_SIZES:
                used, words, extra, x, line_width, eol = wrap_line(
                    emu, strings, text, width, tab
                )
                rows.append(
                    "\t".join(
                        [
                            escape(text),
                            str(width),
                            str(tab),
                            str(used),
                            "|".join(escape(word) for word in words),
                            str(extra),
                            str(x),
                            str(line_width),
                            str(eol),
                        ]
                    )
                )
    return rows


def escape(text: str) -> str:
    return text.replace("\\", "\\\\").replace("\t", "\\t").replace("\n", "\\n")


def layout_paragraph(
    emu: Emulator,
    strings: Strings,
    heap: Heap,
    text: str,
    halign: int,
    valign: int,
    width: int,
    height: int,
    tab: int,
) -> tuple[int, int, list[tuple[list[str], int, int, int, int]]]:
    strings.by_address.clear()
    heap.reset()
    write_text(emu, text)
    emu.uc.mem_write(PARAGRAPH, b"\0" * 0x40)
    emu.set_i32(PARAGRAPH + 0x14, PARA_LINES)
    emu.set_i32(PARAGRAPH + 0x18, PARA_LINES)
    emu.set_i32(PARAGRAPH + 0x1C, PARA_LINES + 28 * LINE_CAPACITY)
    emu.set_i32(PARAGRAPH + 0x20, tab)
    emu.uc.mem_write(PARA_LINES, b"\0" * (28 * LINE_CAPACITY))
    emu.run(
        start=0x4C0C50,
        stop=0x4C0E5E,
        regs={"ecx": PARAGRAPH},
        stack=[TEXT, FONT, halign, valign, width, height],
        own_prologue=True,
    )
    begin = emu.get_i32(PARAGRAPH + 0x14)
    end = emu.get_i32(PARAGRAPH + 0x18)
    lines = []
    for record in range(begin, end, 28):
        words_begin = emu.get_i32(record + 0)
        words_end = emu.get_i32(record + 4)
        words = [
            bytes(strings.get(address)).decode("cp1251")
            for address in range(words_begin, words_end, 12)
        ]
        lines.append(
            (
                words,
                emu.get_i32(record + 0xC),
                emu.get_i32(record + 0x10),
                emu.get_i32(record + 0x14),
                emu.uc.mem_read(record + 0x18, 1)[0],
            )
        )
    return emu.get_i32(PARAGRAPH + 0xC), emu.get_i32(PARAGRAPH + 0x10), lines


PARAGRAPH_CASES = [
    ("one two three four five", 60, 100),
    ("one two three four five", 400, 100),
    ("aaaaaaaaaaaaaaaa bb", 40, 30),
    ("first\nsecond\nthird", 400, 100),
    ("a  b", 400, 13),
    ("the quick brown fox jumps over the lazy dog", 120, 26),
    ("x", 400, 12),
    ("", 400, 100),
]


def table_paragraph(emu: Emulator, strings: Strings, heap: Heap) -> list[str]:
    rows = ["# снято ИСПОЛНЕНИЕМ байтов kdgame.exe -- tools/gen_gold_m8_text.py"]
    rows.append(
        "text\thalign\tvalign\twidth\theight\ttotal_height\ty_offset\tline\twords\textra\tx\tline_width\teol"
    )
    for text, width, height in PARAGRAPH_CASES:
        for halign in range(4):
            for valign in range(3):
                total, offset, lines = layout_paragraph(
                    emu, strings, heap, text, halign, valign, width, height, 0
                )
                if not lines:
                    rows.append(
                        "\t".join(
                            [
                                escape(text),
                                str(halign),
                                str(valign),
                                str(width),
                                str(height),
                                str(total),
                                str(offset),
                                "-1",
                                "",
                                "0",
                                "0",
                                "0",
                                "0",
                            ]
                        )
                    )
                for index, (words, extra, x, line_width, eol) in enumerate(lines):
                    rows.append(
                        "\t".join(
                            [
                                escape(text),
                                str(halign),
                                str(valign),
                                str(width),
                                str(height),
                                str(total),
                                str(offset),
                                str(index),
                                "|".join(escape(word) for word in words),
                                str(extra),
                                str(x),
                                str(line_width),
                                str(eol),
                            ]
                        )
                    )
    return rows


def main() -> int:
    emu = Emulator()
    # `fs:[0]` в x86-32 без дескриптора -- это линейный ноль; отображаем страницу, чтобы кадры
    # SEH обеих функций строились и разбирались как есть.
    emu.uc.mem_map(0, 0x1000)
    heap = Heap()
    strings = Strings()
    write_font(emu)
    install_stl_stubs(emu, heap, strings)

    GOLD_DIR.mkdir(parents=True, exist_ok=True)
    build_rows, hit_rows = table_regions(emu, heap)
    written = [
        ("interface_region_build.tsv", build_rows),
        ("interface_polygon_hit.tsv", hit_rows),
        ("text_wrap_line.tsv", table_wrap(emu, strings)),
        ("text_paragraph.tsv", table_paragraph(emu, strings, heap)),
    ]
    for name, rows in written:
        path = GOLD_DIR / name
        path.write_text("\n".join(rows) + "\n", encoding="utf-8")
        print(f"{path}: {len(rows) - 2} строк")
    return 0


if __name__ == "__main__":
    sys.exit(main())
