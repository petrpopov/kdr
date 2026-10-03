#!/usr/bin/env python3
"""Снять золотые таблицы арифметики ВЗЛОМА (M8, блок 8), ИСПОЛНИВ код оригинала.

Что снимается:

* `sub_527440` — ⭐ ШАНС УСПЕХА взлома. Вся цепочка после геттеров — линейная арифметика без
  единого vtable-вызова, поэтому исполняется как есть: целочисленная разность, `* 2.0f`,
  `+ 30.0f`, `cvttss2si` (ТРУНКАЦИЯ), зажим `> 100 -> 1.0f`, иначе `* 0.01f`. Возврат идёт
  через `fld dword ptr [ebp-4]`, то есть результат берётся ИЗ ПАМЯТИ (x87 Unicorn не моделирует).
* `sub_516C50` — эффективный интеллект: `[ecx+0x48] + [ecx+0x20]`, база `people.txt::wisdom`
  плюс бонус имплантов. Три инструкции, поддельное тело кладётся в SCRATCH.

Выход — TSV в `crates/kdgame/oracle/gold/`, который читает
`crates/kdgame/tests/unit/oracle_m8_math.rs`. Значения `f32` — ШЕСТНАДЦАТЕРИЧНЫМ битовым узором:
эпсилон спрятал бы ровно ту ошибку (`* 0.01f` против `/ 100.0f`), ради которой всё и делается.

    .venv-emu/bin/python tools/gen_gold_m8.py

⚠️ Три константы (`2.0f`, `30.0f`, `0.01f`) НЕ выставляются здесь: они лежат в `.data` образа и
никакой шипнутый скрипт их не переписывает (в отличие от `unit_inv.txt` в `gen_gold_m6.py`).
Их значения проверяются перед прогоном — если образ вдруг окажется другим, генератор упадёт,
а не снимет таблицу молча.
"""

from __future__ import annotations

import struct
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

from emu_oracle import SCRATCH_BASE, Emulator  # noqa: E402

GOLD_DIR = Path(__file__).resolve().parent.parent / "crates/kdgame/oracle/gold"


def _hex32(value: float) -> str:
    return f"{struct.unpack('<I', struct.pack('<f', value))[0]:08x}"


# -- sub_527440: шанс успеха взлома -----------------------------------------------------
#
# Функция начинается с пяти `call` — цепочки геттеров (`actor[6]`, `human[19]`, `stats[8] +
# stats[18]`, `target[3]`, `data[17]`). Они ходят по живым объектам, поэтому вход ставится СРАЗУ
# ПОСЛЕ них, на `sub esi, eax` (0x52746C): к этому моменту `esi` = эффективный интеллект хакера,
# `eax` = `intelligence` робота. Ровно то суждение, которое харнесс сохраняет за собой
# (EMULATOR-ORACLE.md, «функции, ходящие по живым объектам, зовём с середины») — и обе половины
# этой цепочки сняты отдельно: `sub_516C50` золотится ниже, `sub_516C60` — три инструкции
# (`mov eax, [ecx+0x44]; ret`).
#
# Стоп — за концом функции: у неё ДВА выхода (`> 100` и обычный), оба через `mov esp, ebp; pop
# ebp; ret`, и оба приземляются на ловушку возврата харнесса.
CHANCE_START = 0x52746C
CHANCE_STOP = 0x5274B8
#: `[ebp-4]`, куда обе ветки кладут результат перед `fld`. Функция запущена ПОСЛЕ пролога,
#: поэтому `ebp` — кадр харнесса, и адрес считает `local_of_given_frame`.
CHANCE_LOCAL = 4

#: Константы `.data`, которые функция читает. Сверяются, а не выставляются.
CONSTANTS = {
    0x682300: 2.0,
    0x68B6E0: 30.0,
    0x6822EC: 0.009999999776482582,
}


def _chance(emu: Emulator, wisdom_eff: int, intelligence: int) -> float:
    emu.run(
        start=CHANCE_START,
        stop=CHANCE_STOP,
        regs={"esi": wisdom_eff, "eax": intelligence},
        ret="eax",
    )
    return emu.get_f32(Emulator.local_of_given_frame(CHANCE_LOCAL))


def chance_rows(emu: Emulator) -> list[tuple[str, ...]]:
    """Сетка обязана накрыть ОБЕ ветки `cmp eax, 0x64` и обе точки перелома.

    * `w - i` от -40 до +80 шагом 1 — вся рабочая область, включая трункацию отрицательных;
    * `w - i == 35` даёт ровно `100` (ветка `* 0.01f`, результат ровно `1.0f`), `36` даёт
      `102` (ветка литерального `1.0f`) — одно и то же число ДВУМЯ разными инструкциями;
    * реальные пары шипнутых данных: `player` (wisdom 70) и `jenny` (110) против каждого
      значения `tech.txt::intelligence`, которое встречается у роботов;
    * ненулевой бонус имплантов (70 + 45 = 115) — чтобы второе слагаемое `sub_516C50` не
      выпало из проверки;
    * синтетические входы, на которых `sub esi, eax` ЗАВОРАЧИВАЕТ, и такие, где заворота мало
      и `cvttss2si` выходит за `i32`: там оригинал отдаёт «целую неопределённость»
      `0x80000000`, а не насыщение, которое подставил бы Rust `as`.

    ⚠️ `p` всегда ЧЁТНОЕ (`2 * delta + 30`), поэтому строки с `p == 99`, которую просила
    разведка, не существует и существовать не может. Роль «`n * 0.01f` — это не `n / 100`»
    играет `p == 98`: `98 * 0.01f` = `0x3F7AE147`, а `f32(0.98)` = `0x3F7AE148`.
    """
    pairs: list[tuple[int, int]] = []
    for delta in range(-40, 81):
        pairs.append((60 + delta, 60))
    # Шипнутые сложности роботов (все 12 различных значений колонки `intelligence`).
    shipped = [60, 65, 70, 75, 90, 120, 135, 160, 200, 240, 280, 999]
    for wisdom in (70, 110, 115):
        for intelligence in shipped:
            pairs.append((wisdom, intelligence))
    # Границы ветки и её окрестности, явно, чтобы они не зависели от шага сетки выше.
    for delta in (34, 35, 36, 37):
        pairs.append((100 + delta, 100))
    # Синтетика: разность, на которой заворачивает сам `sub esi, eax`...
    pairs.append((2_000_000_000, -2_000_000_000))
    pairs.append((-2_000_000_000, 2_000_000_000))
    # ...и разность, которую `cvttss2si` не может представить в `i32` (|delta| * 2 > 2^31).
    pairs.append((1_500_000_000, -1_500_000_000))
    pairs.append((-1_500_000_000, 1_500_000_000))

    rows = []
    for wisdom_eff, intelligence in sorted(set(pairs)):
        chance = _chance(emu, wisdom_eff, intelligence)
        rows.append((str(wisdom_eff), str(intelligence), _hex32(chance)))
    return rows


# -- sub_516C50: эффективный интеллект --------------------------------------------------
#
# `mov eax, [ecx+0x48]; add eax, [ecx+0x20]; ret` — исполняется целиком, `ecx` указывает на
# поддельный пул статов в SCRATCH. Стоп на `ret`: к этому моменту результат уже в eax.
WISDOM_START = 0x516C50
WISDOM_STOP = 0x516C56
WISDOM_BASE_FIELD = 0x20
WISDOM_BONUS_FIELD = 0x48


def wisdom_rows(emu: Emulator) -> list[tuple[str, ...]]:
    """База `people.txt::wisdom` плюс бонус имплантов, включая переполнение.

    Значения базы — реальные `wisdom` шипнутых героев; бонусы — шаг `equipment.txt`
    (`basic_effect` имплантов) плюс ноль и отрицательный. Последняя пара проверяет, что
    оригинал ЗАВОРАЧИВАЕТ, как и всякий `add`, — то же самое уже снято для резистов
    (`implant_resistance_wrap.tsv`).
    """
    bases = [0, 10, 15, 20, 25, 35, 40, 50, 70, 110, 999]
    bonuses = [-10, 0, 5, 15, 45, 90]
    pairs = [(base, bonus) for base in bases for bonus in bonuses]
    pairs.append((0x7FFF_FFFF, 1))
    pairs.append((-0x8000_0000, -1))

    rows = []
    for base, bonus in pairs:
        emu.set_i32(SCRATCH_BASE + WISDOM_BASE_FIELD, base)
        emu.set_i32(SCRATCH_BASE + WISDOM_BONUS_FIELD, bonus)
        value = emu.run(
            start=WISDOM_START,
            stop=WISDOM_STOP,
            regs={"ecx": SCRATCH_BASE},
            ret="eax",
        )
        rows.append((str(base), str(bonus), str(value)))
    return rows


TABLES = [
    ("hack_chance.tsv", ("wisdom_eff", "intelligence", "chance_f32"), chance_rows),
    ("hack_wisdom_eff.tsv", ("base", "bonus", "wisdom_eff"), wisdom_rows),
]


def main() -> int:
    emu = Emulator()
    for address, expected in CONSTANTS.items():
        got = emu.get_f32(address)
        if abs(got - expected) > 1e-12:
            print(
                f"образ не тот: [{address:#x}] = {got!r}, ожидалось {expected!r}",
                file=sys.stderr,
            )
            return 1
        print(f"  [{address:#x}] = {got!r}  ({_hex32(got)})")

    GOLD_DIR.mkdir(parents=True, exist_ok=True)
    for filename, header, produce in TABLES:
        rows = produce(emu)
        path = GOLD_DIR / filename
        with path.open("w", encoding="utf-8") as handle:
            handle.write(
                "# снято ИСПОЛНЕНИЕМ байтов kdgame.exe -- tools/gen_gold_m8.py\n"
            )
            handle.write("\t".join(header) + "\n")
            for row in rows:
                handle.write("\t".join(row) + "\n")
        print(f"{path.name}: {len(rows)} строк")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
