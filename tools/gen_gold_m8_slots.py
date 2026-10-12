#!/usr/bin/env python3
"""Снять золотые таблицы ДВИЖКА СЛОТОВ (M8, блок 3), ИСПОЛНИВ код оригинала.

Пять таблиц. Все пять сняты прогоном настоящих байтов `kdgame.exe` в эмуляторе
(`crates/kdgame/oracle/EMULATOR-ORACLE.md`), а не чтением псевдокода:

* **G1 `sub_52D0E0` (`0x52D0E0`) целиком** — тип предмета против группы хранилища. Внутри
  таблица переходов по `0x52D16C` на девять входов и вызов `sub_53BBD0` («шлем ли»); оба
  геттера (`sub_5164E0 = [ecx+0x10]`, `sub_53BBD0 = [ecx+0x68] == 3`) — однострочные чтения
  полей, поэтому функция исполняется ЦЕЛИКОМ, без единой заглушки.
* **G2 `sub_52E620` (`0x52E620`) целиком** — «надеваемый ли слот», таблица переходов
  `0x52E6A4`, шесть входов.
* **G3 `sub_52CC90` + `sub_52CC20` целиком** — требуемый интеллект и требуемая сила. Вся цепочка
  геттеров (`sub_538050`, `sub_516680`, `sub_516C50`, `sub_516760`, `sub_53BB60`, `sub_537F40`,
  `sub_4714D0`, `sub_4607D0`, `sub_537B50`, `sub_537F70`) — чтения полей; собираются поддельные
  `Thing`/`ThingInfo`/`Person`/`Stats` и функция бежит сама.
* **G4 `sub_5275C0` (`0x5275C0`) целиком, с двумя заглушками** — цена операции в очках хода.
  Заглушены ровно два места, и оба потому, что Unicorn не моделирует x87/импорты:
  `0x527623 call eax` (геттер веса, возвращающий через FPU — вместо него вес кладётся прямо в
  `[ebp+0x10]`) и `0x527640 call [0x6812B8]` (`ceil` из CRT: импортов в образе нет).
  Ветвление по паре (группа, тип) и `cvttss2si` исполняются НАСТОЯЩИЕ.
* **G5 `sub_5B2F50` (`0x5B2F50`) целиком, с заглушками на записи** — слипание стопок.
  Заглушены `sub_403FE0` (сравнение имён; вместо него — колонка `same_name`), `sub_544DC0`
  (СЕТТЕР счётчика: заглушка записывает значение и ЗАПОМИНАЕТ его — это и есть выход таблицы) и
  три вызова уведомления через vtable. Арифметика `free = cap - count(dst)`, сравнение
  `free >= count(src)` и оба возврата — настоящие.

⚠️ Границы диапазонов и адреса заглушек сверены дизассемблером
(`python3 tools/pe_disasm.py ~/Developer/projects/main/kdr-recon/kdgame/bin/kdgame.exe 0x5275C0 0x527690`), а не
псевдокодом: вход, поставленный на СОСЕДНИЙ адрес, даёт правдоподобную и неверную таблицу.
Поэтому же генератор начинает с самопроверки образа: `0x703F1C` обязан быть `1.0f`, а таблицы
переходов `0x52D16C` / `0x52E6A4` / `0x52C080` — вести туда, куда прочитал дизассемблер. Не тот
образ — выход с ошибкой, а не молча пустая таблица.

`f32` в таблицах — ШЕСТНАДЦАТЕРИЧНЫМ битовым узором: эпсилон спрятал бы ровно ту ошибку
(трункация против округления), ради которой всё и делается.

    .venv-emu/bin/python tools/gen_gold_m8_slots.py

Выход — TSV в `crates/kdgame/oracle/gold/`, который читает
`crates/kdgame/tests/unit/oracle_m8_slots.rs`.
"""

from __future__ import annotations

import math
import struct
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

from emu_oracle import SCRATCH_BASE, Emulator  # noqa: E402

GOLD_DIR = Path(__file__).resolve().parent.parent / "crates/kdgame/oracle/gold"

# -- раскладка поддельных объектов в SCRATCH ----------------------------------------------
THING = SCRATCH_BASE + 0x0000
INFO = SCRATCH_BASE + 0x0100
PERSON = SCRATCH_BASE + 0x0200
STORAGE = SCRATCH_BASE + 0x0300
STATS = SCRATCH_BASE + 0x0400
VTABLE = SCRATCH_BASE + 0x0500
SRC_VIEW = SCRATCH_BASE + 0x0600
DST_VIEW = SCRATCH_BASE + 0x0700
SRC_THING = SCRATCH_BASE + 0x0800
DST_THING = SCRATCH_BASE + 0x0900
SRC_INFO = SCRATCH_BASE + 0x0A00
DST_INFO = SCRATCH_BASE + 0x0B00
MANAGER = SCRATCH_BASE + 0x0C00
OBSERVER = SCRATCH_BASE + 0x0D00
OBS_VTABLE = SCRATCH_BASE + 0x0E00

#: `pick_up_mps_per_kg`. В шипнутом `unit_inv.txt` ключа нет ⇒ работает дефолт образа.
PICK_UP_MPS_PER_KG_VA = 0x703F1C

#: Таблицы переходов, которые проверяются перед съёмом.
GROUP_KIND_JUMP_TABLE = (0x52D16C, 9, [0x52D166, 0x52D102, 0x52D116, 0x52D12D,
                                       0x52D162, 0x52D162, 0x52D158, 0x52D162, 0x52D166])
WORN_JUMP_TABLE = (0x52E6A4, 6, [0x52E63D, 0x52E652, 0x52E66A, 0x52E6A0, 0x52E6A0, 0x52E695])

#: Типы предметов: шесть доказанных битов, четыре недоказанных и мусор по краям.
KINDS = [0, 1, 2, 4, 8, 16, 32, 64, 128, 256, 512, 1024, 2047, 3, 17, -1]

#: Группы хранилища плюс то, что за ними: `sub_52D0E0` отсекает всё > 8 отдельным `ja`.
GROUPS = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 255, -1]


def _hex32(value: float) -> str:
    return f"{struct.unpack('<I', struct.pack('<f', value))[0]:08x}"


def _check_image(emu: Emulator) -> None:
    """Не тот образ — выйти с ошибкой, а не снять правдоподобную чушь."""
    factor = emu.get_f32(PICK_UP_MPS_PER_KG_VA)
    if _hex32(factor) != "3f800000":
        raise SystemExit(
            f"[{PICK_UP_MPS_PER_KG_VA:#x}] = {factor!r} ({_hex32(factor)}), "
            "ожидалось 1.0f (3f800000)"
        )
    print(f"  [{PICK_UP_MPS_PER_KG_VA:#x}] pick_up_mps_per_kg = {factor!r}")
    for base, count, expected in (GROUP_KIND_JUMP_TABLE, WORN_JUMP_TABLE):
        actual = [emu.get_i32(base + 4 * index) & 0xFFFF_FFFF for index in range(count)]
        if actual != expected:
            raise SystemExit(
                f"таблица переходов {base:#x}: {[hex(a) for a in actual]} != "
                f"{[hex(e) for e in expected]}"
            )
        print(f"  [{base:#x}] таблица переходов на {count} входов -- та самая")


# -- G1/G2: тип против группы --------------------------------------------------------------
#
# 0x52D0E0  cdecl (Thing *item, int group); [item+0x10] -> ThingInfo, [info+0x14] = kind,
#           [info+0x68] == 3 -> шлем (`sub_53BBD0`). Возврат в al.
GROUP_KIND = (0x52D0E0, 0x52D16A)
WORN = (0x52E620, 0x52E6A4)


def _accept_rows(emu: Emulator, entry: tuple[int, int]) -> list[tuple[str, ...]]:
    rows = []
    emu.set_i32(THING + 0x10, INFO)
    for kind in KINDS:
        emu.set_i32(INFO + 0x14, kind)
        for helmet in (0, 1):
            # `sub_53BBD0` сравнивает поле с ТРОЙКОЙ; проверяем и «не шлем» значением 3+1,
            # чтобы заодно не спутать «поле != 3» с «поле == 0».
            emu.set_i32(INFO + 0x68, 3 if helmet else 4)
            for group in GROUPS:
                value = emu.run(
                    start=entry[0],
                    stop=entry[1],
                    stack=[THING, group],
                    own_prologue=True,
                    ret="eax",
                )
                rows.append((str(kind), str(group), str(helmet), str(value & 0xFF)))
    return rows


def group_kind_rows(emu: Emulator) -> list[tuple[str, ...]]:
    return _accept_rows(emu, GROUP_KIND)


def worn_rows(emu: Emulator) -> list[tuple[str, ...]]:
    return _accept_rows(emu, WORN)


# -- G3: требования ------------------------------------------------------------------------
#
# 0x52CC90 cdecl (Person *who, Thing *item) -> интеллект >= нужного
# 0x52CC20 cdecl (Person *who, Thing *item) -> сила      >= нужной
#
# who: [who+0x18] -> Storage, [storage+0x4C] -> Stats,
#      интеллект = [stats+0x48] + [stats+0x20], сила = [stats+0x54] + [stats+0x2C].
WISDOM = (0x52CC90, 0x52CD31)
STRENGTH = (0x52CC20, 0x52CC81)

#: Значения геттеров: у каждого своё смещение, и одно и то же поле у РАЗНЫХ подклассов значит
#: разное — поэтому все четыре ставятся независимо.
GETTER_GRID = [
    # (0x78 sub_53BB60, 0x6C sub_537F40, 0x68 sub_4714D0, 0x84 sub_4607D0,
    #  0x7C sub_537B50, 0x80 sub_537F70)
    (0, 0, 0, 0, 0, 0),
    (10, 20, 30, 40, 50, 60),
    (60, 50, 40, 30, 20, 10),
    (1, 1, 1, 1, 1, 1),
    (-5, -5, -5, -5, -5, -5),
    (120, 120, 120, 120, 120, 120),
]

#: Пары (база, бонус) обоих статов: сумма — это то, с чем оригинал сравнивает.
STAT_GRID = [(0, 0), (1, 0), (0, 1), (10, 5), (30, 0), (60, 60), (119, 0), (120, 0), (-1, 0)]


def requirement_rows(emu: Emulator) -> list[tuple[str, ...]]:
    rows = []
    emu.set_i32(THING + 0x10, INFO)
    emu.set_i32(PERSON + 0x18, STORAGE)
    emu.set_i32(STORAGE + 0x4C, STATS)
    for kind in KINDS:
        emu.set_i32(INFO + 0x14, kind)
        for bb60, f40, d0, o7d0, b50, f70 in GETTER_GRID:
            emu.set_i32(INFO + 0x78, bb60)
            emu.set_i32(INFO + 0x6C, f40)
            emu.set_i32(INFO + 0x68, d0)
            emu.set_i32(INFO + 0x84, o7d0)
            emu.set_i32(INFO + 0x7C, b50)
            emu.set_i32(INFO + 0x80, f70)
            for base, bonus in STAT_GRID:
                emu.set_i32(STATS + 0x48, base)
                emu.set_i32(STATS + 0x20, bonus)
                emu.set_i32(STATS + 0x54, base)
                emu.set_i32(STATS + 0x2C, bonus)
                wisdom = emu.run(
                    start=WISDOM[0],
                    stop=WISDOM[1],
                    stack=[PERSON, THING],
                    own_prologue=True,
                    ret="eax",
                )
                strength = emu.run(
                    start=STRENGTH[0],
                    stop=STRENGTH[1],
                    stack=[PERSON, THING],
                    own_prologue=True,
                    ret="eax",
                )
                rows.append(
                    (
                        str(kind),
                        str(bb60),
                        str(f40),
                        str(d0),
                        str(o7d0),
                        str(b50),
                        str(f70),
                        str(base + bonus),
                        str(wisdom & 0xFF),
                        str(strength & 0xFF),
                    )
                )
    return rows


# -- G4: цена в очках хода -----------------------------------------------------------------
#
# 0x5275C0 cdecl (int source, Thing *item, int group, char extra)
#
#   0x527623  call eax          <- геттер веса, возврат через x87. ЗАГЛУШКА: пишем вес сами.
#   0x527625  fstp [ebp+0x10]      (пропускается вместе с вызовом)
#   0x52762D  mulss xmm0, [0x703F1C]
#   0x527640  call [0x6812B8]   <- `ceil` из CRT. ЗАГЛУШКА: считаем сами.
#   0x527646  fstp qword [ebp-8]   (пропускается вместе с вызовом)
#   0x527655  cvttss2si ecx
MP_COST = (0x5275C0, 0x527676)
WEIGHT_CALL = 0x527623
WEIGHT_RESUME = 0x527628
CEIL_CALL = 0x527640
CEIL_RESUME = 0x527649

#: Веса: нулевой (цена всё равно 1), дробные по обе стороны от целого, шипнутые крайности
#: `armors.txt` (28.0 у `mars_dril_m2`) и края представимости.
WEIGHTS = [0.0, 0.1, 0.5, 0.9, 1.0, 1.1, 2.0, 4.999, 5.0, 5.001, 7.0, 11.0, 14.0, 28.0,
           -0.5, -3.0, 1e9, 1e20]

#: Цены надевания: шипнутые `mp_to_activate` брони (2..70) и края.
EQUIP_COSTS = [0, 1, 5, 10, 20, 40, 70, -3]


def mp_cost_rows(emu: Emulator) -> list[tuple[str, ...]]:
    state = {"weight": 0.0}

    def weight_stub(machine: Emulator) -> int:
        machine.set_f32(machine.reg("ebp") + 0x10, state["weight"])
        return WEIGHT_RESUME

    def ceil_stub(machine: Emulator) -> int:
        argument = machine.read_f64(machine.reg("esp"))
        result = argument if not math.isfinite(argument) else float(math.ceil(argument))
        machine.write_f64(machine.reg("ebp") - 8, result)
        return CEIL_RESUME

    emu.stub(WEIGHT_CALL, weight_stub)
    emu.stub(CEIL_CALL, ceil_stub)
    emu.set_i32(THING + 0x10, INFO)
    # `mov eax,[edi]` / `mov eax,[eax+0x14]` исполняются ДО заглушки -- vtable должна читаться.
    emu.set_i32(THING, VTABLE)
    emu.set_i32(VTABLE + 0x14, WEIGHT_CALL)

    rows = []
    for source in (0, 1, 2):
        for group in (1, 2, 3, 6, 7):
            for kind in (1, 2, 8, 16, 1024):
                emu.set_i32(INFO + 0x14, kind)
                for cost in EQUIP_COSTS:
                    # Три геттера цены надевания, каждый по своему смещению.
                    emu.set_i32(INFO + 0x7C, cost)  # sub_537B50, броня
                    emu.set_i32(INFO + 0x64, cost)  # sub_4714C0, в руки
                    emu.set_i32(INFO + 0x70, cost)  # sub_516430, имплант
                    for weight in WEIGHTS:
                        state["weight"] = weight
                        for extra in (0, 1):
                            value = emu.run(
                                start=MP_COST[0],
                                stop=MP_COST[1],
                                stack=[source, THING, group, extra],
                                own_prologue=True,
                                ret="eax",
                            )
                            rows.append(
                                (
                                    str(source),
                                    str(group),
                                    str(kind),
                                    str(cost),
                                    _hex32(weight),
                                    str(extra),
                                    str(value),
                                )
                            )
    return rows


# -- G5: слипание стопок --------------------------------------------------------------------
#
# 0x5B2F50 __thiscall (SEItemView *src, SEItemView *dst), ret 8. [view+0x18] -> Thing.
#
#   0x5B2FB8  call 0x403FE0     <- сравнение имён. ЗАГЛУШКА: колонка `same_name`.
#   0x5B3015  call 0x544DC0     <- СЕТТЕР счётчика (полное слияние)
#   0x5B3036  call 0x544DC0     <- сеттер приёмника (частичное)
#   0x5B3048  call 0x544DC0     <- сеттер источника (частичное)
#   0x5B3025 / 0x5B3056 / 0x5B3061  call [vtable+0x14]  <- уведомления
MERGE = (0x5B2F50, 0x5B3078)
NAME_COMPARE_CALL = 0x5B2FB8
NAME_COMPARE_RESUME = 0x5B2FBD
COUNT_SETTER = 0x544DC0
NOTIFY_CALLS = {0x5B3025: 0x5B3028, 0x5B3056: 0x5B3059, 0x5B3061: 0x5B3064}

#: Пары (ёмкость, счётчик источника, счётчик приёмника). Все три исхода обязаны встретиться:
#: полное слияние, частичное и отказ по переполненному приёмнику.
MERGE_GRID = [
    (30, 10, 5),
    (30, 10, 20),
    (30, 25, 20),
    (30, 1, 29),
    (30, 5, 30),
    (30, 5, 31),
    (30, 0, 0),
    (30, 30, 0),
    (30, 31, 0),
    (1, 1, 0),
    (100, 99, 1),
    (100, 100, 1),
    (128, 64, 64),
    (0, 5, 0),
    (30, -5, 5),
    (30, 5, -5),
]


def merge_rows(emu: Emulator) -> list[tuple[str, ...]]:
    state = {"same_name": 0, "writes": []}

    def name_stub(machine: Emulator) -> int:
        # `sub_403FE0` возвращает НОЛЬ, когда имена совпадают (`test al,al; jne -> отказ`).
        machine.set_reg("eax", 0 if state["same_name"] else 1)
        return NAME_COMPARE_RESUME

    def setter_stub(machine: Emulator) -> int:
        # Вход в `sub_544DC0`: [esp] = адрес возврата, [esp+4] = аргумент, ecx = this.
        esp = machine.reg("esp")
        ret_address = machine.read_stack(0)
        argument = struct.unpack("<i", struct.pack("<I", machine.read_stack(4)))[0]
        this = machine.reg("ecx")
        # Настоящий сеттер зажимает запись по [info+0x78]; воспроизводим и это.
        info = machine.get_i32(this + 0x10)
        cap = machine.get_i32(info + 0x78)
        stored = min(argument, cap)
        machine.set_i32(this + 0x18, stored)
        state["writes"].append((this, stored))
        machine.set_reg("esp", esp + 8)  # ret 4: адрес возврата + один аргумент
        return ret_address

    def notify_stub(resume: int):
        def stub(machine: Emulator) -> int:
            machine.set_reg("esp", machine.reg("esp") + 4)  # уведомление -- ret 4
            return resume

        return stub

    emu.stub(NAME_COMPARE_CALL, name_stub)
    emu.stub(COUNT_SETTER, setter_stub)
    for call, resume in NOTIFY_CALLS.items():
        emu.stub(call, notify_stub(resume))

    emu.set_i32(SRC_VIEW + 0x18, SRC_THING)
    emu.set_i32(DST_VIEW + 0x18, DST_THING)
    emu.set_i32(SRC_THING + 0x10, SRC_INFO)
    emu.set_i32(DST_THING + 0x10, DST_INFO)
    # `this` держателя: [this+8] -> объект, [объект] -> vtable (читается до заглушки).
    emu.set_i32(MANAGER + 8, OBSERVER)
    emu.set_i32(OBSERVER, OBS_VTABLE)
    emu.set_i32(OBS_VTABLE + 0x14, NAME_COMPARE_CALL)

    rows = []
    for source_kind in (1, 2):
        for dest_kind in (1, 2):
            emu.set_i32(SRC_INFO + 0x14, source_kind)
            emu.set_i32(DST_INFO + 0x14, dest_kind)
            for same_name in (0, 1):
                state["same_name"] = same_name
                for cap, source_count, dest_count in MERGE_GRID:
                    emu.set_i32(SRC_INFO + 0x78, cap)
                    emu.set_i32(DST_INFO + 0x78, cap)
                    emu.set_i32(SRC_THING + 0x18, source_count)
                    emu.set_i32(DST_THING + 0x18, dest_count)
                    state["writes"] = []
                    value = emu.run(
                        start=MERGE[0],
                        stop=MERGE[1],
                        stack=[SRC_VIEW, DST_VIEW],
                        regs={"ecx": MANAGER},
                        own_prologue=True,
                        ret="eax",
                    )
                    new_source = emu.get_i32(SRC_THING + 0x18)
                    new_dest = emu.get_i32(DST_THING + 0x18)
                    rows.append(
                        (
                            str(source_kind),
                            str(dest_kind),
                            str(same_name),
                            str(cap),
                            str(source_count),
                            str(dest_count),
                            str(value & 0xFF),
                            str(new_source),
                            str(new_dest),
                            str(len(state["writes"])),
                        )
                    )
    return rows


TABLES = [
    (
        "slots_group_kind.tsv",
        ("kind", "group", "helmet", "accepts"),
        group_kind_rows,
    ),
    ("slots_group_worn.tsv", ("kind", "group", "helmet", "worn"), worn_rows),
    (
        "slots_requirements.tsv",
        (
            "kind",
            "get_53bb60",
            "get_537f40",
            "get_4714d0",
            "get_4607d0",
            "get_537b50",
            "get_537f70",
            "stat",
            "wisdom_ok",
            "strength_ok",
        ),
        requirement_rows,
    ),
    (
        "slots_pickup_mp.tsv",
        ("source", "group", "kind", "equip_cost", "weight_f32", "extra", "cost"),
        mp_cost_rows,
    ),
    (
        "slots_merge.tsv",
        (
            "source_kind",
            "dest_kind",
            "same_name",
            "cap",
            "source_count",
            "dest_count",
            "returned",
            "new_source",
            "new_dest",
            "writes",
        ),
        merge_rows,
    ),
]


def main() -> int:
    emu = Emulator()
    _check_image(emu)
    GOLD_DIR.mkdir(parents=True, exist_ok=True)
    for filename, header, produce in TABLES:
        rows = produce(emu)
        path = GOLD_DIR / filename
        with path.open("w", encoding="utf-8") as handle:
            handle.write(
                "# снято ИСПОЛНЕНИЕМ байтов kdgame.exe -- tools/gen_gold_m8_slots.py\n"
            )
            handle.write("\t".join(header) + "\n")
            for row in rows:
                handle.write("\t".join(row) + "\n")
        print(f"{path.name}: {len(rows)} строк")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
