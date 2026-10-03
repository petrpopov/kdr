#!/usr/bin/env python3
"""Снять золотые таблицы ЗАГРУЗОЧНОЙ ПОЛОСЫ, ИСПОЛНИВ байты `kdgame.exe`.

Ради чего. Позиция полосы — не «прочитанное из файла число», а `from + f*(to-from)` по паре
границ, и КАКУЮ пару берёт каждая фаза, решает код, а не файл. Ровно там сидит shipped-баг
(фаза эффектов читает диапазон кэша), и ровно такое утверждение чтением дизассемблера не
закрывается: пересказ «наверное, взяли соседнюю пару» выглядит правдоподобно. Здесь каждая
плита исполняется настоящими байтами (`crates/kdgame/oracle/EMULATOR-ORACLE.md`).

Пять таблиц:

* **`load_progress_stores.tsv`** — плиты записи `sub_41C210` (`0x41C389`, `0x41C3E0`, `0x41C437`,
  `0x41C48E`, `0x41C4E5`, `0x41C53C`, `0x41C593`), по одной на средний ключ файла. Таблица
  глобала предварительно ОТРАВЛЯЕТСЯ сигнальным значением, слаб гоняется, и в строку попадают
  те смещения, которые ИЗМЕНИЛИСЬ. Так «каждое число пишется дважды — как `to` предыдущей пары
  и как `from` следующей» становится измерением, а не чтением.
  ⚠️ Крайние ключи `start` (`fstp [ebx]`, `0x41C33F`) и `end` (`fstp [ebx+0x3C]`, `0x41C5E7`)
  снять НЕЛЬЗЯ: значение приходит с x87-стека (`sub_421E90` возвращает в ST0), а Unicorn x87 не
  моделирует. Обе — одна инструкция с явным смещением; они выписаны из дизассемблера и в
  таблице честно помечены `disasm`. Косвенная проверка всё же есть: плиты фаз F и H читают
  `0x70C0E4`, то есть ровно тот слот, куда положен `end`.

* **`load_progress_phase_range.tsv`** — восемь плит `sub_41EF70`, каждая ставит диапазон своей
  фазы (`movss xmm0,[пара+4]` / `sub esp,8` / `movss [esp+4]` / `movss xmm0,[пара]` /
  `movss [esp]` / `call sub_40F1A0`). Исполняется до самого `call`, оба аргумента снимаются со
  стека и прогоняются через тело `sub_46B860` (`0x46B863..0x46B876`) в поддельный виджет —
  так порядок `(from, to)` тоже держится исполнением. Снимается ДВАЖДЫ: на шипнутых числах и
  на «пробном» наборе, где у каждого ключа СВОЁ уникальное значение. Второй набор и делает
  вывод однозначным: на шипнутых числах пара кэша и пара эффектов различимы, но пробный набор
  не оставляет вообще никакой двусмысленности.

* **`load_progress_position.tsv`** — тело `sub_46B7C0` (`0x46B7E3..0x46B7FA`), восемь фаз ×
  семь долей, включая краевые `-0.1` и `1.1`: зажима у оригинала нет, и таблица это держит.

* **`load_progress_fill.tsv`** — арифметика приёмника `sub_475090` (`0x4750FD..0x47511F`):
  `правый_край = cvttss2si((float)ширина * доля + (float)left)`. Ширина берётся из поля
  `+0x5C`, которое конструктор экрана считает как `right - left` (`[ДИЗ 0x4746EC]`). В сетке
  специально есть отрицательные доли (они достижимы, потому что позиция не зажата), точки, где
  `f32` и `f64` дают РАЗНЫЙ пиксель, и вход, на котором `cvttss2si` отдаёт `0x80000000`.

* **`spawn_bar_step.tsv`** — вторая половина, путь свежего уровня: событие 4
  (`0x510568..0x5105A1`, `step = (end-current) / (float)(count+p2+p1+p0)`) и событие 3
  (`0x5105D3..0x5105E9`, `current = step + current`). Реестровый счётчик `sub_50DD10(0x700)`
  заглушён — он линейно перебирает глобальный реестр, которого в эмуляторе нет; заглушка
  возвращает число и снимает аргумент со стека ровно так, как это сделал бы `ret 4`.

    .venv-emu/bin/python tools/gen_gold_load_progress.py

Выход — TSV в `crates/kdgame/oracle/gold/`, читает `crates/kdgame/tests/unit/oracle_load_progress.rs`.
"""

from __future__ import annotations

import struct
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

from emu_oracle import SCRATCH_BASE, Emulator  # noqa: E402

GOLD_DIR = Path(__file__).resolve().parent.parent / "crates/kdgame/oracle/gold"

#: Глобал `qword_70C0A8` — шестнадцать float, восемь перекрывающихся пар.
TABLE = 0x70C0A8

#: Поддельный виджет полосы: `[+0]` from, `[+4]` to (раскладку задаёт сам `sub_46B860`).
BAR = SCRATCH_BASE + 0x0100
#: Поддельный экран загрузки: используется только поле `+0x5C` (ширина прямоугольника).
SCREEN = SCRATCH_BASE + 0x0200
#: Поддельный `SpawnProgressBar`: `+4` end, `+8` current, `+0xC` step, `+0x10` владелец.
SPAWN = SCRATCH_BASE + 0x0300
#: Поддельный payload события 4: три знаковых счётчика подряд.
PAYLOAD = SCRATCH_BASE + 0x0400

#: `[ebp-0x14]` плит записи `sub_41C210` — туда `fstp` кладёт прочитанное число.
STORE_VALUE = Emulator.local_of_given_frame(0x14)

#: Сигнальное значение, которым отравляется таблица перед прогоном плиты записи.
POISON = -987.625

#: Ключ файла -> (начало плиты, останов). Только средние семь: крайние идут через x87.
STORE_SLABS = {
    "geometry": (0x41C389, 0x41C39B),
    "pass": (0x41C3E0, 0x41C3F2),
    "obj": (0x41C437, 0x41C446),
    "lightmap": (0x41C48E, 0x41C4A0),
    "effects": (0x41C4E5, 0x41C4F7),
    "sounds": (0x41C53C, 0x41C54E),
    "cache": (0x41C593, 0x41C5A5),
}

#: Крайние ключи: смещение в структуре взято из ОДНОЙ инструкции `fstp`, исполнить её нельзя.
FSTP_SLOTS = {"start": (0x00, 0x41C33F), "end": (0x3C, 0x41C5E7)}

#: Ключ str_res фазы -> (начало плиты диапазона, адрес `call sub_40F1A0`).
PHASE_SLABS = {
    "ld_loadlevel": (0x41F17B, 0x41F199),
    "ld_loadlevelgeom": (0x41F39C, 0x41F3BA),
    "ld_loadlevelpass": (0x41F640, 0x41F65E),
    "ld_loadlevelobj": (0x41F861, 0x41F87F),
    "ld_loadlevellght": (0x41F94E, 0x41F96C),
    "ld_loadleveleff": (0x41FB2E, 0x41FB4C),
    "ld_loadlevelsound": (0x41FBFA, 0x41FC18),
    "ld_loadlevelend": (0x41FCC6, 0x41FCE4),
}

SET_STEP = (0x46B7E3, 0x46B7FA)
SET_RANGE = (0x46B863, 0x46B877)
FILL = (0x4750FD, 0x47511F)
SPAWN_TOTAL = (0x510568, 0x5105A1)
SPAWN_ONE = (0x5105D3, 0x5105E9)
COUNT_CALL = 0x51057C

#: Шипнутый `Scripts/loadprogress.txt` [ДАН].
SHIPPED = {
    "start": 0.0,
    "geometry": 0.1,
    "pass": 0.2,
    "obj": 0.22,
    "lightmap": 0.27,
    "effects": 0.37,
    "sounds": 0.385,
    "cache": 0.4,
    "end": 0.5,
}

#: Пробный набор: у каждого ключа СВОЁ значение, поэтому «какую пару взяла фаза» читается
#: с одного взгляда и ни с чем не совпадает.
PROBE = {key: float(index + 1) for index, key in enumerate(SHIPPED)}

#: Доли шага фазы. Три первых -- то, что реально шлёт `sub_41EF70`; два последних -- краевые,
#: и они законны именно потому, что зажима в `sub_46B7C0` НЕТ.
STEPS = [0.0, 0.25, 0.5, 0.75, 1.0, -0.1, 1.1]


def _bits(value: float) -> str:
    return struct.pack("<f", value).hex()


def _self_check(emu: Emulator) -> None:
    """Не тот образ -- выйти с ошибкой, а не снять правдоподобную чушь."""
    probes = [
        (0x46B7E3, "f30f104904", "sub_46B7C0: movss xmm1,[ecx+4] -- to"),
        (0x46B7E8, "f30f5c09", "sub_46B7C0: subss xmm1,[ecx] -- to - from"),
        (0x46B7EC, "f30f594d08", "sub_46B7C0: mulss xmm1,[ebp+8] -- * доля"),
        (0x46B7F1, "f30f5809", "sub_46B7C0: addss xmm1,[ecx] -- + from"),
        (0x46B863, "f30f104508", "sub_46B860: movss xmm0,[ebp+8] -- первый аргумент"),
        (0x46B868, "f30f1101", "sub_46B860: movss [ecx],xmm0 -- он же from"),
        (0x41C391, "f30f114308", "sub_41C210: movss [ebx+8] -- from следующей пары"),
        (0x41C396, "f30f114304", "sub_41C210: movss [ebx+4] -- to предыдущей, ТО ЖЕ число"),
        (0x41C33F, "d91b", "sub_41C210: fstp [ebx] -- start, x87"),
        (0x41C5E7, "d95b3c", "sub_41C210: fstp [ebx+0x3C] -- end, x87"),
        (0x41FB3F, "f30f1005e0c07000", "0x41FB3F: эффекты читают 0x70C0E0 -- ПАРУ КЭША"),
        (0x41FCD7, "f30f1005e0c07000", "0x41FCD7: кэш читает тот же 0x70C0E0"),
        (0x4750FD, "660f6e4b5c", "sub_475090: movd xmm1,[ebx+0x5C] -- ширина"),
        (0x475109, "f30f594d08", "sub_475090: mulss xmm1,[ebp+8] -- ширина * доля"),
        (0x475112, "f30f58c8", "sub_475090: addss xmm1,xmm0 -- + left"),
        (0x475116, "f30f2cc1", "sub_475090: cvttss2si eax,xmm1 -- усечение к нулю"),
        (0x4746EC, "8b4118", "ctor экрана: mov eax,[ecx+0x18] -- right"),
        (0x4746EF, "2b4110", "ctor экрана: sub eax,[ecx+0x10] -- минус left"),
        (0x4746F2, "89435c", "ctor экрана: mov [ebx+0x5C],eax -- ширина в поле"),
        (0x510568, "f30f104604", "событие 4: movss xmm0,[esi+4] -- end"),
        (0x51056D, "f30f5c4608", "событие 4: subss xmm0,[esi+8] -- end - current"),
        (0x510598, "f30f5ec8", "событие 4: divss xmm1,xmm0"),
        (0x5105D3, "f30f10460c", "событие 3: movss xmm0,[esi+0xC] -- step"),
        (0x5105D8, "f30f584608", "событие 3: addss xmm0,[esi+8] -- + current"),
    ]
    for address, expected, what in probes:
        actual = bytes(emu.uc.mem_read(address, len(expected) // 2)).hex()
        if actual != expected:
            raise SystemExit(f"[{address:#x}] {actual} != {expected} ({what})")
        print(f"  [{address:#x}] {expected} -- {what}")


# -- T1: плиты записи `sub_41C210` --------------------------------------------------------------


def store_rows(emu: Emulator) -> list[tuple[str, ...]]:
    rows = []
    for key, (start, stop) in STORE_SLABS.items():
        for slot in range(16):
            emu.set_f32(TABLE + 4 * slot, POISON)
        emu.set_f32(STORE_VALUE, SHIPPED[key])
        emu.run(start=start, stop=stop, regs={"ebx": TABLE})
        touched = [
            slot for slot in range(16) if emu.get_f32(TABLE + 4 * slot) != POISON
        ]
        values = {emu.get_f32(TABLE + 4 * slot) for slot in touched}
        if len(values) != 1:
            raise SystemExit(f"{key}: плита положила разные значения {values}")
        rows.append(
            (
                key,
                f"{start:#x}",
                "executed",
                _bits(SHIPPED[key]),
                _bits(values.pop()),
                ",".join(f"{4 * slot:#04x}" for slot in touched),
            )
        )
    for key, (offset, address) in FSTP_SLOTS.items():
        rows.append(
            (key, f"{address:#x}", "disasm", _bits(SHIPPED[key]), _bits(SHIPPED[key]), f"{offset:#04x}")
        )
    return rows


def _fill_table(emu: Emulator, values: dict[str, float]) -> None:
    """Собрать глобал ровно так, как его собирает `sub_41C210`."""
    for slot in range(16):
        emu.set_f32(TABLE + 4 * slot, POISON)
    for key, (offset, _) in FSTP_SLOTS.items():
        emu.set_f32(TABLE + offset, values[key])
    for key, (start, stop) in STORE_SLABS.items():
        emu.set_f32(STORE_VALUE, values[key])
        emu.run(start=start, stop=stop, regs={"ebx": TABLE})
    remaining = [slot for slot in range(16) if emu.get_f32(TABLE + 4 * slot) == POISON]
    if remaining:
        raise SystemExit(f"слоты остались неинициализированными: {remaining}")


# -- T2: какой диапазон ставит каждая фаза ------------------------------------------------------


def _phase_range(emu: Emulator, slab: tuple[int, int]) -> tuple[float, float]:
    emu.run(start=slab[0], stop=slab[1])
    esp = emu.reg("esp")
    pushed = struct.unpack("<ff", emu.uc.mem_read(esp, 8))
    # ...и через тело самого `sub_46B860`, чтобы порядок (from, to) тоже держался исполнением.
    emu.run(start=SET_RANGE[0], stop=SET_RANGE[1], stack=list(pushed), regs={"ecx": BAR})
    return emu.get_f32(BAR), emu.get_f32(BAR + 4)


def phase_range_rows(emu: Emulator) -> list[tuple[str, ...]]:
    rows = []
    for name, values in (("shipped", SHIPPED), ("probe", PROBE)):
        _fill_table(emu, values)
        for stage, slab in PHASE_SLABS.items():
            low, high = _phase_range(emu, slab)
            rows.append((name, stage, f"{slab[0]:#x}", _bits(low), _bits(high)))
    return rows


# -- T3: позиция полосы -------------------------------------------------------------------------


def position_rows(emu: Emulator) -> list[tuple[str, ...]]:
    _fill_table(emu, SHIPPED)
    rows = []
    for stage, slab in PHASE_SLABS.items():
        low, high = _phase_range(emu, slab)
        for step in STEPS:
            emu.run(start=SET_STEP[0], stop=SET_STEP[1], stack=[step], regs={"ecx": BAR})
            rows.append(
                (
                    stage,
                    _bits(low),
                    _bits(high),
                    _bits(step),
                    _bits(emu.get_f32(Emulator.argument(0))),
                )
            )
    # Вторая половина: диапазон -- КОНСТАНТА в коде (`sub_54F320(0.5, 1.0)`), не из файла.
    emu.run(start=SET_RANGE[0], stop=SET_RANGE[1], stack=[0.5, 1.0], regs={"ecx": BAR})
    for local in [0.0, 0.1, 0.25, 0.5, 0.9, 0.91, 1.0]:
        emu.run(start=SET_STEP[0], stop=SET_STEP[1], stack=[local], regs={"ecx": BAR})
        rows.append(
            (
                "logic_half",
                _bits(0.5),
                _bits(1.0),
                _bits(local),
                _bits(emu.get_f32(Emulator.argument(0))),
            )
        )
    return rows


# -- T4: пиксели ---------------------------------------------------------------------------------

#: Прямоугольники: шипнутый `progress.txt`, умолчание кода, вырожденный и сдвинутый за ноль.
RECTS = [(114, 600), (235, 380), (0, 600), (-5, 600), (114, 0)]


def _fill_run(emu: Emulator, left: int, width: int, value: float) -> int:
    emu.set_i32(SCREEN + 0x5C, width)
    return emu.run(
        start=FILL[0], stop=FILL[1], stack=[value], regs={"ebx": SCREEN, "edx": left}
    )


def _discriminating(emu: Emulator) -> list[float]:
    """Доли, на которых `f32`-путь и `f64`-путь дают РАЗНЫЙ пиксель.

    Без них сетка из круглых долей приняла бы порт, переписанный на двойную точность, — ровно
    та ловушка, на которой ловилась `hm_progress_width.tsv`.
    """
    found: list[float] = []
    left, width = RECTS[0]
    seen: set[int] = set()
    # Расхождение живёт ВПЛОТНУЮ к целой границе пикселя, поэтому сетка круглых долей его не
    # видит вовсе: пробуются доли `k/ширина` и их соседи по одному ulp.
    for pixel in range(1, width):
        base = struct.unpack("<f", struct.pack("<f", pixel / width))[0]
        bits = struct.unpack("<I", struct.pack("<f", base))[0]
        for candidate in (bits - 1, bits, bits + 1):
            if candidate in seen:
                continue
            seen.add(candidate)
            value = struct.unpack("<f", struct.pack("<I", candidate))[0]
            single = _fill_run(emu, left, width, value)
            wide = int(float(width) * float(value) + float(left))
            if single != wide:
                found.append(value)
        if len(found) >= 4:
            break
    if not found:
        raise SystemExit("не найдено ни одной доли, различающей f32 и f64 -- сетка вырождена")
    return found


def fill_rows(emu: Emulator) -> list[tuple[str, ...]]:
    values = [
        -1.1,
        -0.10001,
        -0.1,
        -0.0001,
        0.0,
        0.1,
        0.10001,
        0.25,
        1.0 / 3.0,
        0.385,
        0.5,
        0.75,
        0.9999,
        1.0,
        1.1,
        # ⭐ Переполнение: `cvttss2si` отдаёт `0x80000000`, а насыщающий `as i32` Rust'а -- нет.
        1.0e9,
        -1.0e9,
    ]
    values += _discriminating(emu)
    rows = []
    for left, width in RECTS:
        for value in values:
            rows.append(
                (
                    str(left),
                    str(width),
                    _bits(value),
                    str(_fill_run(emu, left, width, value)),
                )
            )
    return rows


# -- T5: шаг спавн-бара ---------------------------------------------------------------------------


def spawn_rows(emu: Emulator) -> list[tuple[str, ...]]:
    counts: list[int] = []

    def _count_stub(machine: Emulator) -> int:
        machine.set_reg("eax", counts[-1] & 0xFFFF_FFFF)
        # `sub_50DD10` -- stdcall (`ret 4`, 0x50DD69): аргумент снимает он сам.
        machine.set_reg("esp", machine.reg("esp") + 4)
        return 0x510581

    emu.stub(COUNT_CALL, _count_stub)
    rows = []
    grid = [
        (0.1, 0.9, (1, 0, 0), 0),
        (0.1, 0.9, (0, 0, 0), 4),
        (0.1, 0.9, (2, 3, 5), 7),
        (0.1, 0.9, (0, 0, 0), 1),
        (0.1, 0.9, (0, 0, 0), 3),
        (0.1, 0.9, (17, 0, 0), 0),
        (0.55, 0.95, (2, 2, 2), 0),
        # ⭐ Нулевой итог: `divss` на нуле -- бесконечность, а не отказ. Проверок у оригинала нет.
        (0.1, 0.9, (0, 0, 0), 0),
        # ⭐ Отрицательный итог достижим: сложение знаковое, а `cvtdq2ps` -- знаковое тоже.
        (0.1, 0.9, (-3, 0, 0), 1),
    ]
    for start, end, payload, count in grid:
        counts.append(count)
        emu.set_f32(SPAWN + 0x04, end)
        emu.set_f32(SPAWN + 0x08, start)
        emu.set_f32(SPAWN + 0x0C, 0.0)
        emu.set_i32(SPAWN + 0x10, SCRATCH_BASE)
        for index, value in enumerate(payload):
            emu.set_i32(PAYLOAD + 4 * index, value)
        emu.run(
            start=SPAWN_TOTAL[0],
            stop=SPAWN_TOTAL[1],
            stack=[0, 0, PAYLOAD],
            regs={"esi": SPAWN},
        )
        step = emu.get_f32(SPAWN + 0x0C)
        emu.run(start=SPAWN_ONE[0], stop=SPAWN_ONE[1], regs={"esi": SPAWN})
        first = emu.get_f32(SPAWN + 0x08)
        emu.run(start=SPAWN_ONE[0], stop=SPAWN_ONE[1], regs={"esi": SPAWN})
        second = emu.get_f32(SPAWN + 0x08)
        rows.append(
            (
                _bits(start),
                _bits(end),
                str(payload[0]),
                str(payload[1]),
                str(payload[2]),
                str(count),
                _bits(step),
                _bits(first),
                _bits(second),
            )
        )
    return rows


def write(name: str, header: tuple[str, ...], rows: list[tuple[str, ...]]) -> None:
    GOLD_DIR.mkdir(parents=True, exist_ok=True)
    path = GOLD_DIR / name
    with path.open("w", encoding="utf-8") as out:
        out.write(
            "# снято ИСПОЛНЕНИЕМ байтов kdgame.exe -- tools/gen_gold_load_progress.py\n"
        )
        out.write("\t".join(header) + "\n")
        for row in rows:
            out.write("\t".join(row) + "\n")
    print(f"{path.relative_to(GOLD_DIR.parents[3])}: {len(rows)} строк")


def main() -> None:
    emu = Emulator()
    print(f"образ: {emu.path}")
    _self_check(emu)
    write(
        "load_progress_stores.tsv",
        ("key", "slab_va", "source", "value_f32", "stored_f32", "slots"),
        store_rows(emu),
    )
    write(
        "load_progress_phase_range.tsv",
        ("set", "stage", "slab_va", "from_f32", "to_f32"),
        phase_range_rows(emu),
    )
    write(
        "load_progress_position.tsv",
        ("stage", "from_f32", "to_f32", "step_f32", "position_f32"),
        position_rows(emu),
    )
    write(
        "load_progress_fill.tsv",
        ("left", "width", "value_f32", "right"),
        fill_rows(emu),
    )
    write(
        "spawn_bar_step.tsv",
        (
            "start_f32",
            "end_f32",
            "payload0",
            "payload1",
            "payload2",
            "group_count",
            "step_f32",
            "after_one_f32",
            "after_two_f32",
        ),
        spawn_rows(emu),
    )


if __name__ == "__main__":
    main()
