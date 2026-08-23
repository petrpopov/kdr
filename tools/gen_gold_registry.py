#!/usr/bin/env python3
"""Снять золотые таблицы ОБЩЕГО СПИСКА СУЩНОСТЕЙ (реестра), ИСПОЛНИВ байты `kdgame.exe`.

Ради чего. Веха `R` переносит реестр целиком, и самое опасное место в нём — **отбор по трём
группам битов** (`docs/superpowers/specs/2026-08-22-entity-registry.md` §5). Три маски лежат в
итераторе, каждая пересекается со словом сущности побитово, и **средняя сравнивается ОДНИМ
БАЙТОМ** (`0x513B14  test byte ptr [ecx+4], bl`). Чтением это не проверяется: наивная реализация
«маска и слово пересекаются» даёт ту же картинку на всех обычных входах и расходится ровно там,
где движок сносит всех, кроме отряда игрока (`sub_50B960(0x700, -5, 0x3B0000)` из захода на
карту). Здесь читать нечего — байты оригинала исполняются.

    .venv-emu/bin/python tools/gen_gold_registry.py

Выход — четыре таблицы в `crates/kdgame/oracle/gold/`:

* `registry_iter_walk.tsv`   — `sub_5205F0` (`begin`) + `sub_513AF0` (`++`) + `sub_5206F0` (`end`)
* `registry_add_slot.tsv`    — `sub_516E90` (добавление, номер = первый свободный слот)
* `registry_count.tsv`       — `sub_50DD10` (счёт проходом)
* `registry_erase_during_walk.tsv` — `sub_51F590` (удаление) ПОСРЕДИ обхода

Что исполняется, а что подделано.

* Реестр — **настоящий глобал** `0x70F648` в отображённом образе, 256 слотов по 4 байта.
  Флаг ленивого запуска `[0x70FA48]` (`0x516550: test al,1`) взводится руками, поэтому
  `sub_516550` сразу отдаёт базу и не зовёт ни `memset` (`0x63FBA4`), ни `atexit` (`0x63FB77`) —
  их в образе нет. Флаг лежит ВПЛОТНУЮ за массивом (`0x70F648 + 0x400 == 0x70FA48`) и слотом не
  является: `memset` по `0x516559` кроет ровно `0x400` байт, то есть слоты `0x70F648..0x70FA44`.
* `sub_5205F0`, `sub_5206F0`, `sub_513AF0`, `sub_516E90`, `sub_50DD10`, `sub_51F590` исполняются
  ЦЕЛИКОМ, со своих прологов. Ни одной заглушки внутри отбора нет вовсе: `sub_513AF0` не делает
  ни единого `call`.
* Подделаны только сущности: 12 байт в свободной памяти, `+0` таблица методов, `+4` номер,
  `+8` слово вида. Больше отбор ничего не читает (`0x513B00 mov ebx,[edx]`,
  `0x513B06 mov ebx,[ebx+8]`).
* `sub_516E90` и `sub_51F590` строят кадр SEH (`mov eax, fs:[0]`), поэтому отображена НУЛЕВАЯ
  страница — приём из `gen_gold_m8_text.py`.
* Единственная заглушка на всю задачу — **деструктор** в `sub_51F590`
  (`0x51F5CD  call dword ptr [eax]`, слот 0 таблицы методов). Он уничтожает объект, а нас
  интересует обнуление слота; заглушка только записывает факт вызова.

Что таблицы доказывают.

* порядок и состав выдачи обхода при любой комбинации трёх масок, включая пределы `0x700` и
  `0x3B0000`, зашитые в САМ итератор, а не в аргумент;
* что средняя маска сравнивается байтом — на строке `0xFFFFFFFB` против отряда;
* что номер выдаётся линейным поиском первой дырки С ИНДЕКСА 1;
* что счёт — это проход, и `0x700` не равен сумме трёх одиночных видов, когда слово вида несёт
  не ровно один бит группы;
* что удаление ПОСРЕДИ обхода законно: слот обнуляется, массив не уплотняется, итератор
  продолжает идти по тем же адресам.

Чего таблицы НЕ доказывают: что именно делает настоящий деструктор сущности (заглушен), и что
происходит при переполнении реестра — ветка «256 занятых» уходит в `CasusImprovisus` через IAT
(`0x516ED1 call dword ptr [0x681208]`), импортов в образе нет, снять её нельзя.

⚠️ Синтетические слова вида. В игре группа `0x700` несёт РОВНО один бит (`0x100` люди, `0x200`
техника, `0x400` торговцы, `[ДИЗ 0x511710]`), а слот 0 не занимает никто (`sub_516E90` ищет
с индекса 1, `[ДИЗ 0x516EB7]`). Раскладки `synthetic` и `edges` нарушают и то и другое НАРОЧНО:
таблица измеряет арифметику отбора, а не содержимое шипнутых карт, и без таких строк вопрос
«пересечение или равенство» неразрешим. В именах раскладок это помечено, в порт как данные они
не переносятся.
"""

from __future__ import annotations

import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

from emu_oracle import SCRATCH_BASE, Emulator  # noqa: E402

GOLD_DIR = Path(__file__).resolve().parent.parent / "crates/kdgame/oracle/gold"

# -- адреса оригинала ---------------------------------------------------------------------

#: Массив реестра: 256 указателей по 4 байта. `[ДИЗ 0x516563 push 0x70F648]`
REGISTRY = 0x70F648
#: Граница массива = база + 0x400. `[ДИЗ 0x520601 lea ecx,[edx+0x400]]`
REGISTRY_END = REGISTRY + 0x400
#: Флаг ленивого запуска, лежит ВПЛОТНУЮ за массивом. `[ДИЗ 0x516550 mov eax,[0x70FA48]]`
LAZY_FLAG = 0x70FA48
#: Сколько слотов. `0x400 / 4`
SLOTS = 0x100

#: `sub_5205F0` = `begin`; `this`(реестр) в `ecx`, `ret 0x10`. Стоп — за `ret`, на `int3`.
BEGIN, BEGIN_STOP = 0x5205F0, 0x52062E
#: `sub_5206F0` = `end`; `this` в `ecx`, `ret 4`.
END, END_STOP = 0x5206F0, 0x52071A
#: `sub_513AF0` = `++`; `this`(ИТЕРАТОР) в `ecx`, аргументов нет, обычный `ret`. Пролога НЕТ.
STEP, STEP_STOP = 0x513AF0, 0x513B37
#: `sub_516E90` = добавление; `this` в `ecx`, `[ebp+8]` = сущность, `ret 4`.
ADD, ADD_STOP = 0x516E90, 0x516F4C
#: `sub_50DD10` = счёт; `[ebp+8]` = маска вида, `ret 4`. Внутри — настоящие `begin`/`end`/`++`.
COUNT, COUNT_STOP = 0x50DD10, 0x50DD6C
#: `sub_51F590` = удаление; `this` в `ecx`, `[ebp+8]` = сущность, `ret 4`.
#: ⚠️ Ветка «слот не мой» уходит на 0x51F5E0 — тот же адрес, что и стоп, поэтому успех
#: проверяется НЕ адресом остановки, а фактом вызова деструктора (см. `Harness.erase`).
ERASE, ERASE_STOP = 0x51F590, 0x51F5E0
#: Внутри `sub_51F590`: `call dword ptr [eax]` — слот 0 таблицы методов, удаляющий деструктор.
ERASE_DTOR_CALL = 0x51F5CD

# -- раскладка подделок -------------------------------------------------------------------

ITERATOR = SCRATCH_BASE + 0x0100  # пять слов: три маски, текущий слот, граница
TMP_ITERATOR = SCRATCH_BASE + 0x0140  # приёмник `end`, строится заново каждую итерацию
VTABLE = SCRATCH_BASE + 0x0200  # таблица методов подделки; +0 — деструктор
DTOR = SCRATCH_BASE + 0x0240  # адрес, подменённый заглушкой деструктора
ENTITIES = SCRATCH_BASE + 0x1000  # сущность слота N лежит по ENTITIES + 0x10*N

#: Что деструктор снимает со стека: адрес возврата + один аргумент (`__thiscall`, `ret 4`).
DTOR_FRAME = 8

#: Предохранитель от зацикливания: слотов всего 256, выдач не может быть больше.
MAX_YIELDS = SLOTS + 4

# -- сетка --------------------------------------------------------------------------------

#: Маски вида. `0x100`/`0x200`/`0x700` встречаются в корпусе; `0xFFFFFFFF` — «шире некуда»,
#: она и показывает, что предел `0x700` зашит в итератор (`0x513B0D test eax,0x700`).
KIND_MASKS = (0x100, 0x200, 0x700, 0xFFFFFFFF)
#: Маски команды. `0xFFFFFFFB` = аргумент `-5` захода на карту: «любой бит младшего байта,
#: кроме 0x04».
TEAM_MASKS = (0xFF, 0x04, 0x0A, 0xFFFFFFFB)
#: Маски состояния. `0xFFFFFFFF` показывает предел `0x3B0000` (`0x513B1E test eax,0x3b0000`).
STATE_MASKS = (0x3B0000, 0x10000, 0x20000, 0xFFFFFFFF)


def signed(value: int) -> int:
    """Слово как его видит `i32`: маска `0xFFFFFFFB` — это тот самый аргумент `-5`."""
    return value - (1 << 32) if value >= (1 << 31) else value


def word(kind: int, team: int, state: int) -> int:
    """Слово `+8`: вид (`0x700`) | команда (младший байт) | состояние (старшие биты)."""
    return kind | team | state


#: Раскладки. Ключ — номер слота, значение — слово вида. Пропущенный номер = пустой слот.
LAYOUTS: dict[str, dict[int, int]] = {
    # Главная. Слот 1 ПУСТ, слот 255 занят, две дырки в середине занятого диапазона.
    "mixed": {
        2: word(0x100, 0x01, 0x10000),  # человек, команда 1, на карте
        3: word(0x100, 0x02, 0x10000),  # человек, команда 2
        4: word(0x100, 0x04, 0x10000),  # человек, ОТРЯД ИГРОКА -- различающая строка 1
        # 5 -- дырка посреди занятого диапазона
        6: word(0x100, 0x08, 0x20000),  # человек, команда 8, внутри носителя
        7: word(0x200, 0x0A, 0x10000),  # техника, команда 2|8 -- несколько бит сразу
        8: word(0x400, 0x01, 0x10000),  # торговец
        9: word(0x200, 0x04, 0x20000),  # техника отряда, внутри носителя
        10: word(0x100, 0x04, 0x40000),  # бит 18 -- вне 0x3B0000, различающая строка 3
        11: word(0x100, 0x00, 0x10000),  # команда 0: не проходит ни по какой маске команды
        12: word(0x000, 0x04, 0x10000),  # вид 0 -- различающая строка 2
        13: word(0x400, 0x04, 0x10000),  # торговец отряда
        # 14 -- вторая дырка
        255: word(0x200, 0x08, 0x20000),  # последний слот занят
    },
    # Синтетическая: слова вида, каких в игре не бывает. Ради вопроса «пересечение или
    # равенство» и ради разницы между 0x700 и суммой трёх одиночных видов.
    "synthetic": {
        1: word(0x300, 0x01, 0x10000),  # ДВА бита вида сразу
        2: word(0x000, 0x01, 0x10000),  # ни одного бита вида
        3: word(0x700, 0x01, 0x10000),  # все три бита вида
        4: word(0x100, 0x01, 0x30000),  # оба бита состояния сразу
        5: word(0x100, 0xFF, 0x10000),  # весь младший байт
        6: word(0x100, 0x01, 0x40000),  # только бит 18
    },
    # Края массива. Слот 0 занят НАРОЧНО: добавление его никогда не занимает, но итератор
    # стартует с `база-4` и первым же шагом попадает именно в него.
    "edges": {
        0: word(0x100, 0x01, 0x10000),
        1: word(0x100, 0x01, 0x10000),
        254: word(0x200, 0x02, 0x20000),
        255: word(0x400, 0x04, 0x10000),
    },
    # Пустой реестр: обход обязан не выдать ничего при любых масках.
    "empty": {},
}

#: Сколько строк таблицы обхода не выдают НИ ОДНОГО слота. Отбор сверяется с моделью,
#: выписанной с `0x513B06..0x513B23` (`_selects`), строка в строку; эта константа —
#: ВТОРОЙ предохранитель, чтобы молчаливое вырождение сетки было видно числом.
#: 103 = 64 (раскладка `empty`, там выдавать нечего ни при каких масках) + 39 сужений,
#: где выжившее пересечение пусто (например `edges` при маске команды `0x0A`: команд
#: `1`, `2`, `4` там нет ни одной подходящей паре с нужным состоянием).
EXPECTED_EMPTY_WALK_ROWS = 103

# -- различающие строки --------------------------------------------------------------------
#
# Четыре комбинации, на которых наивная реализация расходится с оригиналом. Каждая записана
# как: раскладка, три маски, слот и ожидание «выдан / не выдан». Ожидание НЕ подгоняется под
# прогон — оно выписано из инструкций, и расхождение валит генератор.

DISCRIMINATING = (
    (
        "1. маска команды 0xFFFFFFFB против отряда: сравнение идёт БАЙТОМ",
        "mixed",
        (0x700, 0xFFFFFFFB, 0x3B0000),
        4,
        False,
        "0x513B14 test byte [ecx+4],bl: 0xFB & 0x04 == 0 -> ОТКАЗ. "
        "Полное слово дало бы 0xFFFFFFFB & 0x10104 == 0x10100 -> приём",
    ),
    (
        "2. маска вида 0xFFFFFFFF против слова без вида: предел 0x700 зашит в итератор",
        "mixed",
        (0xFFFFFFFF, 0xFF, 0x3B0000),
        12,
        False,
        "0x513B0D test eax,0x700: (0xFFFFFFFF & 0x10004) & 0x700 == 0 -> ОТКАЗ, "
        "хотя пересечение с маской непусто",
    ),
    (
        "3. маска состояния 0xFFFFFFFF против бита 18: предел 0x3B0000 зашит в итератор",
        "mixed",
        (0x700, 0xFF, 0xFFFFFFFF),
        10,
        False,
        "0x513B1E test eax,0x3b0000: (0xFFFFFFFF & 0x40104) & 0x3B0000 == 0 -> ОТКАЗ",
    ),
    (
        "4. проходит по виду и состоянию, но НЕ по команде: нужны ВСЕ ТРИ пересечения",
        "mixed",
        (0x700, 0x04, 0x3B0000),
        2,
        False,
        "0x513B17 je: 0x04 & 0x01 == 0 -> ОТКАЗ, хотя 0x700 и 0x3B0000 пересеклись",
    ),
)

#: Спутник четвёртой строки: на той же комбинации отряд ВЫДАЁТСЯ. Без этого «не выдан»
#: объяснялся бы тем, что обход не выдаёт вообще ничего.
DISCRIMINATING_COMPANIONS = (
    ("mixed", (0x700, 0xFFFFFFFB, 0x3B0000), 2, True),
    ("mixed", (0x700, 0x04, 0x3B0000), 4, True),
    ("mixed", (0xFFFFFFFF, 0xFF, 0x3B0000), 2, True),
    ("mixed", (0x700, 0xFF, 0xFFFFFFFF), 2, True),
)


def _selects(entity: int, kind_mask: int, team_mask: int, state_mask: int) -> bool:
    """Модель отбора, выписанная с `0x513B06..0x513B23`. Только для самопроверки.

    ⛔ Таблицу пишет ИСПОЛНЕНИЕ. Эта функция нужна затем, чтобы расхождение нашего чтения с
    оригиналом было громким, а не молчаливым; если они разошлись — прав оригинал, а генератор
    обязан упасть.
    """
    if ((entity & kind_mask) & 0x700) == 0:  # 0x513B0B/0x513B0D
        return False
    if ((team_mask & 0xFF) & (entity & 0xFF)) == 0:  # 0x513B14, ТОЛЬКО младшие байты
        return False
    return ((state_mask & entity) & 0x3B0000) != 0  # 0x513B1C/0x513B1E


def _self_check(emu: Emulator) -> None:
    """Не тот образ — выйти с ошибкой, а не снять правдоподобную чушь."""
    probes = [
        (0x516550, "a148fa7000", "sub_516550: mov eax,[0x70FA48] -- флаг ленивого запуска"),
        (0x516559, "6800040000", "push 0x400 -- memset кроет ровно 256 слотов"),
        (0x516563, "6848f67000", "push 0x70F648 -- база массива"),
        (0x5205F0, "558bec", "sub_5205F0: push ebp; mov ebp,esp"),
        (0x520601, "8d8a00040000", "lea ecx,[edx+0x400] -- граница обхода"),
        (0x52061A, "8d4afc", "lea ecx,[edx-4] -- it[3] = база-4, слот 0 в обходе"),
        (0x52062B, "c21000", "ret 0x10 -- четыре аргумента на стеке, реестр в ecx"),
        (0x513AF0, "83410c04", "sub_513AF0: add [ecx+0xc],4 -- шаг"),
        (0x513B06, "8b5b08", "mov ebx,[ebx+8] -- слово вида сущности"),
        (0x513B0D, "a900070000", "test eax,0x700 -- предел вида ЗАШИТ в итератор"),
        (0x513B14, "845904", "test byte ptr [ecx+4],bl -- средняя маска ТОЛЬКО байтом"),
        (0x513B1E, "a900003b00", "test eax,0x3b0000 -- предел состояния ЗАШИТ в итератор"),
        (0x513B36, "c3", "ret -- аргументов нет"),
        (0x5206F0, "558bec", "sub_5206F0: push ebp; mov ebp,esp"),
        (0x520717, "c20400", "ret 4"),
        (0x516EB7, "b801000000", "sub_516E90: mov eax,1 -- поиск дырки С ИНДЕКСА 1"),
        (0x516EC0, "833c8200", "cmp dword ptr [edx+eax*4],0 -- слот пуст?"),
        (0x516F35, "894104", "mov [ecx+4],eax -- номер = индекс слота"),
        (0x516F38, "890c82", "mov [edx+eax*4],ecx -- реестр[индекс] = сущность"),
        (0x50DD1A, "6800003b00", "sub_50DD10: push 0x3b0000 -- состояние «не сужать»"),
        (0x50DD1F, "68ff000000", "push 0xff -- команда «не сужать»"),
        (0x51F5BD, "390c90", "sub_51F590: cmp [eax+edx*4],ecx -- слот действительно мой?"),
        (0x51F5C2, "c7049000000000", "mov [eax+edx*4],0 -- слот ОБНУЛЯЕТСЯ, не уплотняется"),
        (ERASE_DTOR_CALL, "ff10", "call dword ptr [eax] -- деструктор, ЗАГЛУШЕН"),
    ]
    for address, expected, what in probes:
        actual = bytes(emu.uc.mem_read(address, len(expected) // 2)).hex()
        if actual != expected:
            raise SystemExit(f"[{address:#x}] {actual} != {expected} ({what})")
        print(f"  [{address:#x}] {expected} -- {what}")
    if REGISTRY + 0x400 != LAZY_FLAG:
        raise SystemExit("флаг ленивого запуска обязан лежать вплотную за массивом")
    print(f"  [{LAZY_FLAG:#x}] = {REGISTRY:#x} + 0x400 -- флаг за массивом, слотом не является")


class Harness:
    """Настоящий глобальный реестр в отображённом образе плюс поддельные сущности."""

    def __init__(self, emu: Emulator) -> None:
        self.emu = emu
        # Кадр SEH у `sub_516E90` и `sub_51F590`: в x86-32 у Unicorn сегмент FS нулевой.
        emu.uc.mem_map(0, 0x1000)
        # Флаг ленивого запуска взводим руками: тогда `sub_516550` сразу отдаёт базу и не
        # зовёт ни memset, ни atexit -- обоих в образе нет (импорты не отображены).
        emu.set_i32(LAZY_FLAG, 1)
        emu.set_i32(VTABLE, DTOR)
        # По адресу заглушки обязан стоять отображённый, разбираемый байт.
        emu.uc.mem_write(DTOR, b"\xc3")
        emu.stub(DTOR, self._destructor)
        self.destroyed: list[int] = []

    # -- подделки ------------------------------------------------------------------

    def _destructor(self, machine: Emulator) -> int:
        """Слот 0 таблицы методов: `__thiscall`, один аргумент, чистит его сам (`ret 4`)."""
        return_address = machine.read_stack(0)
        self.destroyed.append(machine.reg("ecx"))
        machine.set_reg("esp", machine.reg("esp") + DTOR_FRAME)
        machine.set_reg("eax", 0)
        return return_address

    def entity(self, slot: int) -> int:
        return ENTITIES + 0x10 * slot

    def seed(self, layout: dict[int, int]) -> None:
        """Обнулить все 256 слотов и разложить сущности раскладки."""
        for index in range(SLOTS):
            self.emu.set_i32(REGISTRY + 4 * index, 0)
        for slot, kind_word in layout.items():
            address = self.entity(slot)
            self.emu.set_i32(address + 0x00, VTABLE)
            self.emu.set_i32(address + 0x04, slot)
            self.emu.set_i32(address + 0x08, kind_word)
            self.emu.set_i32(REGISTRY + 4 * slot, address)
        self.destroyed = []

    # -- вызовы оригинала ----------------------------------------------------------

    def begin(self, kind: int, team: int, state: int) -> None:
        self.emu.run(
            start=BEGIN,
            stop=BEGIN_STOP,
            regs={"ecx": REGISTRY},
            stack=[ITERATOR, signed(kind), signed(team), signed(state)],
            own_prologue=True,
        )

    def at_end(self) -> bool:
        """`end` строится ЗАНОВО каждую итерацию — ровно как в каноническом цикле."""
        self.emu.run(
            start=END,
            stop=END_STOP,
            regs={"ecx": REGISTRY},
            stack=[TMP_ITERATOR],
            own_prologue=True,
        )
        return self.emu.get_i32(ITERATOR + 0x0C) == self.emu.get_i32(
            TMP_ITERATOR + 0x0C
        ) and self.emu.get_i32(ITERATOR + 0x10) == self.emu.get_i32(TMP_ITERATOR + 0x10)

    def step(self) -> None:
        """`sub_513AF0` пролога НЕ имеет: она начинается сразу с `add [ecx+0xc],4`."""
        self.emu.run(start=STEP, stop=STEP_STOP, regs={"ecx": ITERATOR})

    def current(self) -> int:
        """Номер слота, на котором стоит итератор: `(it[3] - база) / 4`."""
        pointer = self.emu.get_i32(ITERATOR + 0x0C) & 0xFFFF_FFFF
        if not REGISTRY <= pointer < REGISTRY_END:
            raise SystemExit(f"итератор ушёл за массив: {pointer:#x}")
        return (pointer - REGISTRY) // 4

    def walk(self, kind: int, team: int, state: int) -> list[int]:
        """Полный обход `begin` -> `++` -> `end`, как его делает вызывающий."""
        self.begin(kind, team, state)
        return self.drain()

    def drain(self, hook=None) -> list[int]:
        yielded: list[int] = []
        while not self.at_end():
            slot = self.current()
            # it[3] -- указатель на СЛОТ; сущность лежит по указателю из слота.
            entity = self.emu.get_i32(self.emu.get_i32(ITERATOR + 0x0C)) & 0xFFFF_FFFF
            entity_id = self.emu.get_i32(entity + 4)
            if entity != self.entity(slot) or entity_id != slot:
                raise SystemExit(
                    f"слот {slot}: указатель {entity:#x}, номер в сущности {entity_id}"
                )
            yielded.append(slot)
            if hook is not None:
                hook(len(yielded) - 1, slot)
            self.step()
            if len(yielded) > MAX_YIELDS:
                raise SystemExit("обход не заканчивается")
        return yielded

    def add(self, kind_word: int) -> tuple[int, int, int]:
        """`sub_516E90`: вернуть (ответ функции, номер в сущности, что легло в слот)."""
        new_entity = ENTITIES + 0x10 * SLOTS
        self.emu.set_i32(new_entity + 0x00, VTABLE)
        self.emu.set_i32(new_entity + 0x04, -1)
        self.emu.set_i32(new_entity + 0x08, kind_word)
        returned = self.emu.run(
            start=ADD,
            stop=ADD_STOP,
            regs={"ecx": REGISTRY},
            stack=[new_entity],
            own_prologue=True,
        )
        assigned = self.emu.get_i32(new_entity + 0x04)
        stored = self.emu.get_i32(REGISTRY + 4 * assigned) & 0xFFFF_FFFF
        return returned, assigned, 1 if stored == new_entity else 0

    def count(self, kind_mask: int) -> int:
        """`sub_50DD10`: внутри настоящие `sub_516550`/`begin`/`end`/`++`, заглушек нет."""
        return self.emu.run(
            start=COUNT, stop=COUNT_STOP, stack=[signed(kind_mask)], own_prologue=True
        )

    def erase(self, slot: int) -> int:
        """`sub_51F590`: обнулить слот и позвать деструктор. Вернуть слот ПОСЛЕ вызова."""
        before = len(self.destroyed)
        self.emu.run(
            start=ERASE,
            stop=ERASE_STOP,
            regs={"ecx": REGISTRY},
            stack=[self.entity(slot)],
            own_prologue=True,
        )
        if len(self.destroyed) != before + 1:
            # Ветка «слот не мой» уходит на тот же адрес, что и стоп; отличаем по деструктору.
            raise SystemExit(f"удаление слота {slot}: деструктор не позван, сверка не прошла")
        return self.emu.get_i32(REGISTRY + 4 * slot) & 0xFFFF_FFFF


# -- сборка таблиц --------------------------------------------------------------------------


def _layout_column(layout: dict[int, int]) -> str:
    if not layout:
        return "none"
    return ",".join(f"{slot}:{kind_word:#x}" for slot, kind_word in sorted(layout.items()))


def _sequence(yielded: list[int]) -> str:
    return ",".join(str(slot) for slot in yielded) if yielded else "none"


WALK_HEADER = ("layout", "slots", "kind_mask", "team_mask", "state_mask", "yielded", "n")


def collect_walk(harness: Harness) -> tuple[list[tuple[str, ...]], dict]:
    rows: list[tuple[str, ...]] = []
    problems: list[str] = []
    answers: dict[tuple[str, int, int, int], list[int]] = {}

    for name, layout in LAYOUTS.items():
        harness.seed(layout)
        column = _layout_column(layout)
        for kind in KIND_MASKS:
            for team in TEAM_MASKS:
                for state in STATE_MASKS:
                    yielded = harness.walk(kind, team, state)
                    answers[(name, kind, team, state)] = yielded
                    expected = [
                        slot
                        for slot in sorted(layout)
                        if _selects(layout[slot], kind, team, state)
                    ]
                    if yielded != expected:
                        problems.append(
                            f"{name} ({kind:#x},{team:#x},{state:#x}): оригинал выдал "
                            f"{_sequence(yielded)}, наше чтение инструкций ждало "
                            f"{_sequence(expected)} -- ПРАВ ОРИГИНАЛ, чтение неверно"
                        )
                    rows.append(
                        (
                            name,
                            column,
                            f"{kind:#x}",
                            f"{team:#x}",
                            f"{state:#x}",
                            _sequence(yielded),
                            str(len(yielded)),
                        )
                    )

    _report(problems)
    return rows, answers


def check_walk(answers: dict) -> None:
    """Самопроверка таблицы обхода. Падает, если сетка вырождена или не различает."""
    problems: list[str] = []

    # 1. Четыре различающие строки.
    for title, name, masks, slot, present, why in DISCRIMINATING:
        if (name, *masks) not in answers:
            problems.append(
                f"различающая строка «{title}» ОТСУТСТВУЕТ в таблице: сетка не содержит "
                f"раскладку {name} с масками {[hex(mask) for mask in masks]}"
            )
            continue
        yielded = answers[(name, *masks)]
        actual = slot in yielded
        mark = "ok  " if actual == present else "FAIL"
        print(f"  {mark} {title}")
        print(f"       {why}")
        print(f"       раскладка {name}, маски {[hex(m) for m in masks]}")
        print(f"       ответ оригинала: {_sequence(yielded)}; слот {slot} "
              f"{'выдан' if actual else 'НЕ выдан'}")
        if actual != present:
            problems.append(f"различающая строка «{title}»: слот {slot} ждали {present}")

    for name, masks, slot, present in DISCRIMINATING_COMPANIONS:
        if (name, *masks) not in answers:
            problems.append(f"спутник {name} {[hex(mask) for mask in masks]} отсутствует в сетке")
            continue
        yielded = answers[(name, *masks)]
        if (slot in yielded) != present:
            problems.append(
                f"спутник {name} {[hex(m) for m in masks]}: слот {slot} ждали {present}"
            )

    # 2. Вырожденность.
    sequences = {tuple(value) for value in answers.values()}
    if len(sequences) < 2:
        problems.append("все строки обхода выдают одну и ту же последовательность")
    empty = [key for key, value in answers.items() if not value]
    if len(empty) != EXPECTED_EMPTY_WALK_ROWS:
        problems.append(
            f"строк без единой выдачи {len(empty)}, задумано {EXPECTED_EMPTY_WALK_ROWS}"
        )
    print(f"  ok   различных последовательностей {len(sequences)}, пустых строк {len(empty)}")

    # 3. Покрытие сетки.
    seen_kinds = {kind_word & 0x700 for layout in LAYOUTS.values() for kind_word in layout.values()}
    for required in (0x100, 0x200, 0x400):
        if required not in seen_kinds:
            problems.append(f"в раскладках нет вида {required:#x}")
    seen_teams = {kind_word & 0xFF for layout in LAYOUTS.values() for kind_word in layout.values()}
    for required in (0x01, 0x02, 0x04, 0x08, 0x0A):
        if required not in seen_teams:
            problems.append(f"в раскладках нет команды {required:#x}")
    seen_states = {
        kind_word & 0xFFFF0000 for layout in LAYOUTS.values() for kind_word in layout.values()
    }
    for required in (0x10000, 0x20000, 0x40000):
        if required not in seen_states:
            problems.append(f"в раскладках нет состояния {required:#x}")
    used = {(kind, team, state) for _, kind, team, state in answers}
    for kind in KIND_MASKS:
        for team in TEAM_MASKS:
            for state in STATE_MASKS:
                if (kind, team, state) not in used:
                    problems.append(f"сетка не накрыла маски {kind:#x}/{team:#x}/{state:#x}")
    print("  ok   сетка накрыла три вида, пять команд, три состояния и 64 тройки масок")

    _report(problems)


#: Раскладки занятости для `sub_516E90`. Значение — занятые слоты.
ADD_LAYOUTS: tuple[tuple[str, list[int]], ...] = (
    ("empty", []),
    ("zero_taken", [0]),
    ("contiguous_1_3", [1, 2, 3]),
    ("hole_at_3", [1, 2, 4, 5]),
    ("hole_at_1", [2, 3, 4]),
    ("tail_then_hole", [1, 2, 3, 4, 5]),
    ("scattered", [1, 2, 3, 7, 9, 200, 255]),
    ("all_but_255", list(range(1, 255))),
    ("all_but_128", [slot for slot in range(1, 256) if slot != 128]),
)

ADD_HEADER = ("layout", "occupied", "kind_word", "returned", "assigned", "slot_holds_entity")


def collect_add(harness: Harness) -> list[tuple[str, ...]]:
    rows: list[tuple[str, ...]] = []
    problems: list[str] = []
    new_word = word(0x100, 0x01, 0x10000)

    for name, occupied in ADD_LAYOUTS:
        harness.seed({slot: word(0x100, 0x01, 0x10000) for slot in occupied})
        returned, assigned, holds = harness.add(new_word)
        expected = next(slot for slot in range(1, SLOTS) if slot not in occupied)
        if assigned != expected or returned != expected or holds != 1:
            problems.append(
                f"{name}: оригинал выдал {assigned} (ответ {returned}, слот {holds}), "
                f"наше чтение ждало {expected} -- ПРАВ ОРИГИНАЛ"
            )
        rows.append(
            (
                name,
                _ranges(occupied),
                f"{new_word:#x}",
                str(returned),
                str(assigned),
                str(holds),
            )
        )

    if rows[0][4] != "1":
        problems.append("пустой реестр обязан отдать 1, а не 0")
    if rows[1][4] != "1":
        problems.append("занятый слот 0 не должен мешать: поиск идёт с индекса 1")
    _report(problems)
    print(f"  ok   пустой реестр -> {rows[0][4]}, занятый слот 0 -> {rows[1][4]} (поиск с 1)")
    return rows


def _ranges(slots: list[int]) -> str:
    """Занятость компактно: `1-254`, `1,2,3,7`. Строка остаётся самодостаточной."""
    if not slots:
        return "none"
    parts: list[str] = []
    start = previous = slots[0]
    for slot in slots[1:]:
        if slot == previous + 1:
            previous = slot
            continue
        parts.append(str(start) if start == previous else f"{start}-{previous}")
        start = previous = slot
    parts.append(str(start) if start == previous else f"{start}-{previous}")
    return ",".join(parts)


COUNT_HEADER = ("layout", "slots", "kind_mask", "n")

#: Маски вида для счёта. `sub_50DD10` две другие маски зашивает в «не сужать»
#: (`0xFF` и `0x3B0000`), поэтому колонка одна.
COUNT_MASKS = (0x700, 0x100, 0x200, 0x400, 0xFFFFFFFF)


def collect_count(harness: Harness) -> list[tuple[str, ...]]:
    rows: list[tuple[str, ...]] = []
    problems: list[str] = []
    totals: dict[tuple[str, int], int] = {}

    for name, layout in LAYOUTS.items():
        harness.seed(layout)
        column = _layout_column(layout)
        for mask in COUNT_MASKS:
            got = harness.count(mask)
            totals[(name, mask)] = got
            expected = sum(
                1 for kind_word in layout.values() if _selects(kind_word, mask, 0xFF, 0x3B0000)
            )
            if got != expected:
                problems.append(
                    f"{name} маска {mask:#x}: оригинал насчитал {got}, "
                    f"наше чтение ждало {expected} -- ПРАВ ОРИГИНАЛ"
                )
            rows.append((name, column, f"{mask:#x}", str(got)))

    # Обязательное: 0x700 против суммы трёх одиночных видов.
    for name in LAYOUTS:
        singles = sum(totals[(name, mask)] for mask in (0x100, 0x200, 0x400))
        print(f"  {name}: 0x700 -> {totals[(name, 0x700)]}, 0x100+0x200+0x400 -> {singles}")
    if totals[("mixed", 0x700)] != sum(totals[("mixed", mask)] for mask in (0x100, 0x200, 0x400)):
        problems.append("на mixed сумма трёх видов обязана совпасть с 0x700")
    if totals[("synthetic", 0x700)] == sum(
        totals[("synthetic", mask)] for mask in (0x100, 0x200, 0x400)
    ):
        problems.append(
            "на synthetic разница между 0x700 и суммой трёх видов ОБЯЗАНА быть видна"
        )
    _report(problems)
    return rows


ERASE_HEADER = (
    "layout",
    "slots",
    "kind_mask",
    "team_mask",
    "state_mask",
    "erase_at_step",
    "erase_target",
    "erased_slot",
    "yielded",
    "baseline",
    "slot_after",
    "dtor_called",
)

#: Маски обхода, посреди которого удаляем. `0x700/0xFF/0x3B0000` — «не сужать»: так ходят
#: `sub_50B960` и `sub_50DD10`.
ERASE_MASKS = (0x700, 0xFF, 0x3B0000)


def collect_erase(harness: Harness, baseline: list[int]) -> list[tuple[str, ...]]:
    rows: list[tuple[str, ...]] = []
    problems: list[str] = []
    layout = LAYOUTS["mixed"]
    column = _layout_column(layout)

    def run(step_at: int, target: str) -> None:
        harness.seed(layout)
        state: dict[str, int] = {}

        def hook(index: int, slot: int) -> None:
            if index != step_at:
                return
            if target == "current":
                victim = slot
            elif target == "ahead":
                victim = baseline[index + 1]
            elif target == "ahead_two":
                victim = baseline[index + 2]
            else:  # behind
                victim = baseline[index - 1]
            state["victim"] = victim
            state["after"] = harness.erase(victim)
            state["dtor"] = 1

        harness.begin(*ERASE_MASKS)
        yielded = harness.drain(hook)
        if "victim" not in state:
            problems.append(f"{target} на шаге {step_at}: до шага обход не дошёл")
            return
        victim = state["victim"]
        # Чтение инструкций: итератор -- указатель ВНУТРЬ массива, обнулённый слот пропускается
        # (0x513B02 test ebx,ebx). Значит удалённый ВПЕРЕДИ выпадает из выдачи, а удалённый
        # позади или текущий -- нет, обход туда уже не вернётся.
        expected = (
            list(baseline)
            if target in ("current", "behind")
            else [slot for slot in baseline if slot != victim]
        )
        if yielded != expected:
            problems.append(
                f"{target} на шаге {step_at} (слот {victim}): оригинал выдал "
                f"{_sequence(yielded)}, наше чтение ждало {_sequence(expected)} -- ПРАВ ОРИГИНАЛ"
            )
        if state["after"] != 0:
            problems.append(f"{target} на шаге {step_at}: слот {victim} не обнулён")
        rows.append(
            (
                "mixed",
                column,
                *(f"{mask:#x}" for mask in ERASE_MASKS),
                str(step_at),
                target,
                str(victim),
                _sequence(yielded),
                _sequence(baseline),
                str(state["after"]),
                str(state["dtor"]),
            )
        )

    for step_at in range(len(baseline)):
        run(step_at, "current")
    for step_at in range(len(baseline) - 1):
        run(step_at, "ahead")
    for step_at in range(len(baseline) - 2):
        run(step_at, "ahead_two")
    for step_at in range(1, len(baseline)):
        run(step_at, "behind")

    _report(problems)
    removed = [row for row in rows if row[6] == "ahead"]
    print(
        f"  ok   удаление посреди обхода: слот обнуляется, массив не уплотняется; "
        f"{len(removed)} строк «слот впереди» показывают его пропуск"
    )
    return rows


def _report(problems: list[str]) -> None:
    if problems:
        # ⛔ Не подгонять: сообщить, что оригинал повёл себя иначе, и не писать таблицу молча.
        for line in problems:
            print(f"РАСХОЖДЕНИЕ: {line}", file=sys.stderr)
        raise SystemExit(1)


# -- запись ---------------------------------------------------------------------------------

COMMENT_HEADER = (
    "снято ИСПОЛНЕНИЕМ байтов kdgame.exe -- tools/gen_gold_registry.py",
    "",
    "Реестр -- настоящий глобал 0x70F648 (256 слотов по 4 байта) в отображённом образе.",
    "Флаг ленивого запуска [0x70FA48] взведён руками, поэтому sub_516550 сразу отдаёт базу.",
    "sub_5205F0 (begin), sub_5206F0 (end), sub_513AF0 (++), sub_516E90 (добавить),",
    "sub_50DD10 (счёт), sub_51F590 (удалить) исполняются ЦЕЛИКОМ, со своих прологов.",
    "Единственная заглушка -- деструктор сущности (0x51F5CD call [eax]).",
    "",
    "Числа: маски и слова вида -- в hex с 0x; номера слотов и счётчики -- десятичные.",
)


def write(
    name: str,
    header: tuple[str, ...],
    rows: list[tuple[str, ...]],
    extra: tuple[str, ...],
) -> None:
    GOLD_DIR.mkdir(parents=True, exist_ok=True)
    path = GOLD_DIR / name
    with path.open("w", encoding="utf-8") as out:
        for line in COMMENT_HEADER + extra:
            out.write(f"# {line}\n" if line else "#\n")
        out.write("\t".join(header) + "\n")
        for row in rows:
            out.write("\t".join(row) + "\n")
    print(f"{path.relative_to(GOLD_DIR.parents[3])}: {len(rows)} строк")


WALK_EXTRA = (
    "",
    "registry_iter_walk.tsv -- обход begin -> ++ -> end.",
    "Колонки:",
    "  layout      -- имя раскладки; synthetic и edges НАРОЧНО синтетические (см. генератор)",
    "  slots       -- вся раскладка: номер:слово_вида через запятую; пропущенный номер = пусто",
    "  kind_mask   -- маска вида, it[0]   (проверка: (слово & маска) & 0x700)",
    "  team_mask   -- маска команды, it[1] (проверка: МЛАДШИЙ БАЙТ маски & младший байт слова)",
    "  state_mask  -- маска состояния, it[2] (проверка: (слово & маска) & 0x3B0000)",
    "  yielded     -- номера слотов в порядке выдачи, либо none",
    "  n           -- сколько выдано",
    "",
    "Различающие строки (без них таблица примет наивную реализацию):",
    "  1. kind=0x700 team=0xFFFFFFFB state=0x3B0000 -- слот 4 (0x10104) НЕ выдан:",
    "     0x513B14 сравнивает байтом, 0xFB & 0x04 == 0. По полному слову был бы приём.",
    "  2. kind=0xFFFFFFFF team=0xFF state=0x3B0000 -- слот 12 (0x10004) НЕ выдан:",
    "     предел 0x700 зашит в итератор (0x513B0D), а не берётся из аргумента.",
    "  3. kind=0x700 team=0xFF state=0xFFFFFFFF -- слот 10 (0x40104) НЕ выдан:",
    "     предел 0x3B0000 зашит в итератор (0x513B1E); бит 18 обход не видит.",
    "  4. kind=0x700 team=0x04 state=0x3B0000 -- слот 2 (0x10101) НЕ выдан, слот 4 выдан:",
    "     нужны ВСЕ ТРИ пересечения одновременно.",
    "",
    "Ещё один факт прогона: раскладка edges занимает слот 0, и он ВЫДАЁТСЯ.",
    "Итератор стартует с базы-4 (0x52061A lea ecx,[edx-4]), поэтому слот 0 в обходе есть,",
    "хотя добавление его никогда не занимает (0x516EB7 mov eax,1).",
)

ADD_EXTRA = (
    "",
    "registry_add_slot.tsv -- sub_516E90, выдача номера.",
    "Колонки:",
    "  layout            -- имя раскладки занятости",
    "  occupied          -- занятые слоты, диапазонами: 1-254 = слоты с 1 по 254",
    "  kind_word         -- слово вида добавляемой сущности (на выдачу номера не влияет)",
    "  returned          -- что функция оставила в eax",
    "  assigned          -- что легло в [сущность+4]",
    "  slot_holds_entity -- 1, если реестр[assigned] указывает на эту сущность",
    "",
    "Поиск идёт линейно С ИНДЕКСА 1 (0x516EB7 mov eax,1): пустой реестр даёт 1, а не 0,",
    "и занятый слот 0 на выдачу не влияет. Номера переиспользуются: дырка отдаётся раньше",
    "хвоста.",
    "",
    "Чего в таблице НЕТ: ветка переполнения (все 255 слотов заняты). Она уходит в",
    "CasusImprovisus через IAT (0x516ED1 call dword ptr [0x681208]); импортов в образе нет.",
)

COUNT_EXTRA = (
    "",
    "registry_count.tsv -- sub_50DD10, счёт проходом.",
    "Колонки:",
    "  layout    -- имя раскладки",
    "  slots     -- вся раскладка: номер:слово_вида",
    "  kind_mask -- единственный аргумент; две другие маски функция зашивает в «не сужать»",
    "               (0x50DD1F push 0xff, 0x50DD1A push 0x3b0000)",
    "  n         -- ответ функции",
    "",
    "На раскладке mixed 0x700 равен сумме 0x100+0x200+0x400: у каждого слова ровно один бит",
    "вида. На synthetic равенство ЛОМАЕТСЯ в обе стороны -- слово с двумя битами вида",
    "считается дважды, слово без битов вида не считается вовсе, хотя лежит в реестре.",
)

ERASE_EXTRA = (
    "",
    "registry_erase_during_walk.tsv -- sub_51F590 ПОСРЕДИ обхода.",
    "Колонки:",
    "  erase_at_step -- на какой по счёту выдаче (с нуля) вызвано удаление",
    "  erase_target  -- current = удаляем слот, на котором стоим; ahead = следующий по обходу;",
    "                   ahead_two = через один; behind = предыдущий, уже выданный",
    "  erased_slot   -- какой слот удалён",
    "  yielded       -- полная последовательность выдачи ПРИ удалении",
    "  baseline      -- та же последовательность БЕЗ удаления",
    "  slot_after    -- содержимое реестр[erased_slot] после вызова (0x51F5C2 обнуляет)",
    "  dtor_called   -- 1, если позван деструктор (0x51F5CD); им же отличается ветка успеха",
    "",
    "Это ограничение №1 спеки, снятое ИСПОЛНЕНИЕМ: удаление во время обхода законно ровно",
    "потому, что слот обнуляется, а массив НЕ уплотняется. Итератор -- указатель внутрь",
    "массива (it[3]), соседи не сдвигаются; удалённый впереди слот просто пропускается",
    "(0x513B02 test ebx,ebx), удалённый позади не влияет ни на что.",
    "Вектор с уплотнением здесь дал бы другую последовательность.",
)


def main() -> int:
    emu = Emulator()
    print(f"образ: {emu.path}")
    _self_check(emu)
    harness = Harness(emu)

    print("\n-- обход --")
    walk_rows, answers = collect_walk(harness)
    check_walk(answers)
    write("registry_iter_walk.tsv", WALK_HEADER, walk_rows, WALK_EXTRA)

    print("\n-- добавление --")
    write("registry_add_slot.tsv", ADD_HEADER, collect_add(harness), ADD_EXTRA)

    print("\n-- счёт --")
    write("registry_count.tsv", COUNT_HEADER, collect_count(harness), COUNT_EXTRA)

    print("\n-- удаление посреди обхода --")
    baseline = answers[("mixed", *ERASE_MASKS)]
    print(f"  базовая последовательность: {_sequence(baseline)}")
    write(
        "registry_erase_during_walk.tsv",
        ERASE_HEADER,
        collect_erase(harness, baseline),
        ERASE_EXTRA,
    )
    return 0


if __name__ == "__main__":
    sys.exit(main())
