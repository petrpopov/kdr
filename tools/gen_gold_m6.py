#!/usr/bin/env python3
"""Снять золотые таблицы боевой арифметики, ИСПОЛНИВ код оригинала.

Это то, чего в проекте не хватало для `kdgame.exe`: не «наш Rust против нашего чтения
дизассемблера», а **наш Rust против того, что оригинал реально считает**. Байты берутся из
`kdgame.exe` и исполняются (`tools/emu_oracle.py`); ни игры, ни wine, ни Parallels.

Выход — TSV в `crates/kdgame/oracle/gold/`, который читает `crates/kdgame/tests/unit/oracle_m6_math.rs`.

    .venv-emu/bin/python tools/gen_gold_m6.py

⚠️ Константы `unit_inv.txt` кладутся в глобалы ЯВНО, шипнутыми значениями. В образе лежат
компилированные умолчания, а игра переписывает их из файла при загрузке; сверять надо на том же,
на чём живёт порт. Значения совпадают с гейтом `tests/logic_movepoints.rs`.
"""

from __future__ import annotations

import math
import struct
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

from emu_oracle import Emulator  # noqa: E402

GOLD_DIR = Path(__file__).resolve().parent.parent / "crates/kdgame/oracle/gold"

# Глобалы, куда ридер unit_inv.txt (sub_531020) кладёт константы.
SHIPPED_GLOBALS = {
    0x703F28: 7.0,  # grenade_throw_factor1
    0x703F2C: 0.07,  # grenade_throw_factor2
    0x703F30: 10.0,  # grenade_throw_factor3
    0x703F34: 10.0,  # grenade_throw_factor4
    0x703F38: 90.0,  # grenade_accuracy_factor
    0x703F3C: 3.3,  # grenade_distance_factor
    0x703F54: 70.0,  # explosion_damage_base
}
#: `explosion_damage_factor` живёт в .bss и шипнутый файл строки для него не даёт — в рантайме 0.
EXPLOSION_DAMAGE_FACTOR_ADDRESS = 0x70FC44

#: Состояние вещественного ГПСЧ (`sub_510BE0`).
RNG_REAL_STATE = 0x702B4C


def _f32(value: float) -> float:
    """Округлить до single, чтобы записанное в таблицу читалось Rust'ом бит-в-бит."""
    return struct.unpack("<f", struct.pack("<f", value))[0]


def _hex32(value: float) -> str:
    return f"{struct.unpack('<I', struct.pack('<f', value))[0]:08x}"


def _fresh() -> Emulator:
    emu = Emulator()
    for address, value in SHIPPED_GLOBALS.items():
        emu.set_f32(address, value)
    emu.set_f32(EXPLOSION_DAMAGE_FACTOR_ADDRESS, 0.0)
    return emu


# -- sub_5273C0: радиус разброса гранаты ------------------------------------------------
#
# Стоп стоит на `pop ebp` ПОСЛЕДНЕЙ ветки (0x52743B), а не на её первой инструкции: средняя
# ветка (радиус в пределах зажима) кладёт результат в [ebp+0xC] только на 0x527432, и стоп
# раньше этого вернул бы входную дистанцию вместо ответа. Ранние ветки уходят туда же через
# ловушку возврата.
#
# Первые три инструкции функции -- получение ловкости через цепочку указателей
# (sub_538050 -> sub_516680 -> sub_581860). Входим СРАЗУ ПОСЛЕ них, положив ловкость в eax:
# ровно то значение, которое вернула бы цепочка. Арифметика дальше исполняется вся, как есть.
SCATTER_START = 0x5273D9
SCATTER_STOP = 0x52743B


def scatter_rows(emu: Emulator) -> list[tuple[str, ...]]:
    rows = []
    for dexterity in (0, 5, 10, 20, 30, 45, 60, 80, 100, 110, 111, 150, 200):
        for distance in (0.0, 0.5, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.5, 9.0, 12.0, 100.0):
            emu.run(
                start=SCATTER_START,
                stop=SCATTER_STOP,
                regs={"eax": dexterity},
                stack=[0, _f32(distance)],
                ret="xmm1_f32",
            )
            # Обе ветки зажима возвращают через [ebp+0xC], средняя -- через xmm1; читаем то,
            # что функция реально положила в свой слот возврата.
            radius = emu.get_f32(Emulator.argument(1))
            rows.append((str(dexterity), _hex32(distance), _hex32(radius)))
    return rows


# -- sub_527310: точность броска --------------------------------------------------------
#
# Та же цепочка получения ловкости пропускается. Плюс подменяется вызов CRT `ceil` через IAT
# 0x6812B8: импортов в образе нет. Подмена берёт double со стека, считает ceil и кладёт
# результат туда же, куда его положил бы `fstp qword ptr [ebp-8]`, после чего исполнение
# продолжается С ЭТОЙ инструкции пропущенным -- всё остальное (cvttss2si, зажимы) исполняется.
ACCURACY_START = 0x52732C
ACCURACY_CALL_CEIL = 0x52738B
ACCURACY_AFTER_FSTP = 0x527394
ACCURACY_STOP = 0x5273BC


def _ceil_stub(emu: Emulator) -> int:
    argument = emu.read_f64(emu.reg("esp"))
    # CRT `ceil` пропускает бесконечность и NaN как есть, и это НЕ теоретический случай:
    # нулевой радиус разброса даёт GAF/0 = +inf, а дальше `cvttss2si` превращает её в
    # 0x80000000 -- отрицательное, из-за чего нижний зажим отдаёт 0. Округлять здесь до int
    # значило бы стереть ровно тот квирк, который мы и пришли измерить.
    rounded = argument if not math.isfinite(argument) else float(math.ceil(argument))
    emu.write_f64(Emulator.local_of_given_frame(8), rounded)
    return ACCURACY_AFTER_FSTP


def accuracy_rows(emu: Emulator) -> list[tuple[str, ...]]:
    emu.stub(ACCURACY_CALL_CEIL, _ceil_stub)
    rows = []
    for dexterity in (0, 5, 10, 20, 30, 45, 60, 80, 100, 110, 111, 150, 200):
        for distance in (0.0, 0.5, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.5, 9.0, 12.0, 100.0):
            accuracy = emu.run(
                start=ACCURACY_START,
                stop=ACCURACY_STOP,
                regs={"eax": dexterity},
                stack=[0, _f32(distance)],
                ret="eax",
            )
            rows.append((str(dexterity), _hex32(distance), str(accuracy)))
    return rows


# -- sub_527CC0: предельная дальность броска --------------------------------------------
#
# Три ведущих call'а -- получение силы (sub_516760); входим после них с силой в eax.
REACH_START = 0x527CDA
REACH_STOP = 0x527CEE


def reach_rows(emu: Emulator) -> list[tuple[str, ...]]:
    rows = []
    for strength in (0, 1, 5, 10, 20, 30, 40, 50, 75, 100, 150, 255):
        emu.run(start=REACH_START, stop=REACH_STOP, regs={"eax": strength}, ret="xmm0_f32")
        reach = emu.get_f32(Emulator.local_of_given_frame(4))
        rows.append((str(strength), _hex32(reach)))
    return rows


# -- sub_510BE0: вещественный бросок ГПСЧ -----------------------------------------------
#
# Исполняется ЦЕЛИКОМ, включая sub_510E40 (метод Шрейга): ни одного пропуска, ни одной
# подмены. Проверяет и рекуррентность, и масштаб 2^-31, и то, что верх диапазона замкнут.
RNG_START = 0x510BE0
RNG_STOP = 0x510C11


def rng_rows(emu: Emulator) -> list[tuple[str, ...]]:
    rows = []
    # Последние пять сидов подобраны так, чтобы СЛЕДУЮЩЕЕ состояние попало в верхнюю полосу,
    # где `(state - 1) * 2^-31` округляется в single ровно до 1.0: иначе замкнутость верха
    # диапазона осталась бы непроверенной. `570515015` -- первый сид ПОД полосой.
    for seed in (
        1,
        2,
        42,
        12345,
        48271,
        1_899_818_559,
        247_665_088,
        495_330_176,
        75_184_839,
        322_849_927,
        570_515_015,
    ):
        emu.set_i32(RNG_REAL_STATE, seed)
        emu.run(start=RNG_START, stop=RNG_STOP, ret="eax")
        state = emu.get_i32(RNG_REAL_STATE)
        draw = emu.get_f32(Emulator.local_of_own_frame(4))
        rows.append((str(seed), str(state), _hex32(draw)))
    return rows


# -- sub_584D60, хвост: порог разрыва тела ----------------------------------------------
#
# Исполняется РОВНО сравнение и вывод: от `movd xmm1, [ebp-4]` до инструкции, которая ставит
# бит. Останавливаемся на `push 0x200000` и на адресе, куда уходит `jb`, — какой из двух
# адресов оказался последним, тот и есть ответ.
GIB_START = 0x584E74
GIB_SET_BIT = 0x584E94
GIB_SKIPPED = 0x584EA0
#: Заведомо недостижимый предел: останов делают САМИ развилки через emu_stop, а `until`
#: у Unicorn останавливает ПЕРЕД инструкцией, и хук на нём тогда не сработал бы.
GIB_BEYOND = 0x584EE0


def gib_rows(emu: Emulator) -> list[tuple[str, ...]]:
    """Куда уходит `jb`, тот ответ и записываем.

    Обе развилки помечены остановом: `GIB_SET_BIT` -- бит ставится, `GIB_SKIPPED` -- ветка
    пропущена. Никакой арифметики здесь не считается, читается исход самой инструкции.
    """
    reached: dict[str, int] = {}

    def mark(target: int):
        def handler(inner: Emulator, _target: int = target) -> int:
            reached["at"] = _target
            inner.uc.emu_stop()
            return _target

        return handler

    emu.stub(GIB_SET_BIT, mark(GIB_SET_BIT))
    emu.stub(GIB_SKIPPED, mark(GIB_SKIPPED))

    rows = []
    for total in (-90, -1, 0, 1, 39, 40, 41, 69, 70, 71, 139, 140, 1000, 1_000_000):
        reached.clear()
        emu.set_i32(Emulator.local_of_given_frame(4), total)
        emu.run(start=GIB_START, stop=GIB_BEYOND, ret="eax")
        at = reached.get("at")
        if at is None:
            raise RuntimeError(f"порог разрыва: ни одна развилка не достигнута при {total}")
        rows.append((str(total), "1" if at == GIB_SET_BIT else "0"))
    return rows


TABLES = [
    ("grenade_scatter_radius.tsv", ("dexterity", "distance_f32", "radius_f32"), scatter_rows),
    ("grenade_throw_accuracy.tsv", ("dexterity", "distance_f32", "accuracy"), accuracy_rows),
    ("grenade_max_throw.tsv", ("strength", "reach_f32"), reach_rows),
    ("rng_real_draw.tsv", ("seed", "next_state", "draw_f32"), rng_rows),
    ("damage_tears_body_apart.tsv", ("total_damage", "torn"), gib_rows),
]


def main() -> int:
    GOLD_DIR.mkdir(parents=True, exist_ok=True)
    for filename, header, produce in TABLES:
        emu = _fresh()
        rows = produce(emu)
        path = GOLD_DIR / filename
        with path.open("w", encoding="utf-8") as handle:
            handle.write(
                "# Снято ИСПОЛНЕНИЕМ кода kdgame.exe (tools/gen_gold_m6.py + "
                "tools/emu_oracle.py).\n"
                "# Не редактировать руками: перегенерировать.\n"
                "# Значения f32 записаны шестнадцатеричным битовым узором.\n"
            )
            handle.write("\t".join(header) + "\n")
            for row in rows:
                handle.write("\t".join(row) + "\n")
        print(f"{path.relative_to(GOLD_DIR.parent.parent.parent)}: {len(rows)} строк")
    return 0


if __name__ == "__main__":
    sys.exit(main())
