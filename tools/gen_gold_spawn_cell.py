#!/usr/bin/env python3
"""Снять золотую таблицу ВЫБОРА КЛЕТКИ в зоне расстановки, ИСПОЛНИВ байты `kdgame.exe`.

Ради чего. Когда движок сажает тело в зону, клетку он выбирает жребием: `sub_515B80` (слот 8
фабрики расстановки) сперва делает РОВНО `count` случайных попыток, а если ни одна не подошла —
идёт сплошным перебором от начала. От этого зависит не только то, кому какая клетка достанется,
но и СКОЛЬКО жребиев уходит из целочисленного потока, то есть всё, что читает случайные числа
следом. У порта это `draw_free_hex` (`crates/kdgame/src/logic/spawn_runtime.rs`), написанный по
дизассемблеру, и до сих пор его правота держалась нашим ЧТЕНИЕМ инструкций: тест, посчитанный
руками по выписанной формуле, подтвердит и неверно выписанную формулу. Здесь читать нечего —
байты исполняются, а порядок опроса записывает заглушка предиката в тот момент, когда до неё
реально дошло исполнение (приём — `crates/kdgame/oracle/EMULATOR-ORACLE.md`).

Как снимается. `sub_515B80` исполняется ЦЕЛИКОМ, со своего пролога и до `ret 0xc`, без пропусков:
единственный настоящий `call` внутри — это `0x515BA1 call 0x510C20`, целочисленный жребий, и он
исполняется по-настоящему, поэтому поток двигают байты оригинала, а не наша модель. Подделываются
только данные вокруг:

* зона — пара `{начало, конец}` в свободной памяти, элементы по 8 байт; в первом слове элемента
  лежит его НОМЕР, поэтому по содержимому кандидата видно, какую клетку у предиката спросили;
* приёмник `this` (в `ecx`) — объект с таблицей методов, у которой по смещению `0x24` стоит
  адрес-заглушка: предикат «клетка годится» подменён Python-обработчиком. Он читает кандидата,
  отвечает «годится» только на заранее выбранную клетку, снимает со стека 12 байт (адрес возврата
  и два аргумента — вызываемая функция чистит их сама, `__thiscall` + `ret 8`) и возвращает адрес
  продолжения;
* состояние целочисленного потока сеется прямо в глобал `0x702B44` — это то же слово, которое
  двигает `sub_50B750`, поэтому `Lehmer::with_states(зерно, …)` в порте стартует с той же точки.

    .venv-emu/bin/python tools/gen_gold_spawn_cell.py

Выход — `crates/kdgame/oracle/gold/spawn_cell_draw.tsv`, читает
`crates/kdgame/tests/unit/oracle_spawn_cell.rs`.

Что таблица доказывает, а что нет.

Доказано ИСПОЛНЕНИЕМ:

* число попыток первого цикла (ровно `count`) и то, что второй цикл идёт подряд от нуля;
* КАЖДОЕ значение жребия — номера первых `count` опрошенных клеток и есть ответы `sub_510C20`;
* расход потока: колонка `rng_after` — состояние `0x702B44` ПОСЛЕ прогона, и на зоне из одной
  клетки оно равно зерну, то есть жребий не тратится вовсе;
* в первом цикле кандидат кладётся в приёмник ДО проверки (колонка `probe_via` = `out`: заглушка
  получает указатель на приёмник, а не в вектор), во втором — только после успеха
  (`probe_via` = `zone`, а приёмник дописывается уже после ответа предиката).

НЕ доказано исполнением и здесь не утверждается: что именно проверяет настоящий предикат (слот 9,
`sub_55CB70` -> `sub_55B250`) — он подменён заглушкой; ширина следа по коду габарита снята
отдельно дизассемблером и записана в доке `draw_free_hex`. Код габарита в этой таблице проходит
насквозь как число и ни на что не влияет.
"""

from __future__ import annotations

import struct
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

from emu_oracle import SCRATCH_BASE, Emulator  # noqa: E402

GOLD_DIR = Path(__file__).resolve().parent.parent / "crates/kdgame/oracle/gold"

#: `sub_515B80` — слот 8 фабрики расстановки, «выбрать клетку зоны». Исполняется со своего
#: пролога; `stop` стоит за `ret 0xc`, на первом `int3` выравнивания.
ENTRY = 0x515B80
STOP = 0x515C34

#: `dword_702B44` — состояние ЦЕЛОЧИСЛЕННОГО потока (модульный док `logic/rng.rs`).
RNG_STATE = 0x702B44
#: `dword_702B40` — модуль того же объекта-генератора, `0x7FFFFFFF` в шипнутой `.data`.
RNG_MODULUS = 0x702B40

#: Раскладка подделок в свободной памяти.
VECTOR_HEADER = SCRATCH_BASE + 0x0000  # пара {начало, конец}
RECEIVER = SCRATCH_BASE + 0x0010  # `this`: в +0 указатель на таблицу методов
VTABLE = SCRATCH_BASE + 0x0020  # таблица методов; +0x24 — предикат
OUT_PAIR = SCRATCH_BASE + 0x0060  # приёмник ответа, 8 байт
PREDICATE = SCRATCH_BASE + 0x0080  # адрес, подменённый заглушкой
ZONE_DATA = SCRATCH_BASE + 0x1000  # элементы зоны по 8 байт

#: Что заглушка снимает со стека: адрес возврата + два аргумента (`__thiscall`, `ret 8`).
PREDICATE_FRAME = 12

#: Код габарита — четвёртый аргумент слота 8. Проходит в предикат насквозь; здесь заглушка,
#: поэтому число произвольное и в таблице не колонка, а константа.
SIZE_CODE = 4

#: «Годных клеток нет» — номер заведомо вне зоны.
NO_FREE = -1

#: Зёрна целочисленного потока. Разные по величине, все внутри `1..MODULUS-1`.
SEEDS = (1, 12345, 1_999_999_973)

#: Размеры зоны. `1` снимается отдельным набором (см. `single_cell`), здесь — остальные.
#: Выбраны так, чтобы накрыть ОБЕ ветки делителя в `sub_50B8E0`: на `2` домен `0x7FFFFFFE`
#: делится нацело (`% n == 0`), на `8` и `37` — нет, и делитель там ищется удвоением окна.
SIZES = (2, 8, 37)

COMMENT_HEADER = (
    "снято ИСПОЛНЕНИЕМ байтов kdgame.exe -- tools/gen_gold_spawn_cell.py",
    "",
    "sub_515B80 (слот 8 фабрики расстановки) исполняется ЦЕЛИКОМ, со своего пролога до ret 0xc.",
    "Жребий 0x515BA1 call 0x510C20 исполняется по-настоящему и двигает глобал 0x702B44;",
    "подменён только предикат «клетка годится» (слот 9, смещение 0x24 таблицы методов).",
    "",
    "Колонки:",
    "  set        -- набор: all_occupied | one_free | single_cell",
    "  seed       -- чем засеян целочисленный поток (0x702B44) ПЕРЕД прогоном",
    "  count      -- сколько клеток в зоне",
    "  free       -- номер годной клетки, либо none",
    "  result     -- что вернула функция: 1 нашла, 0 не нашла",
    "  probes     -- номера клеток в том порядке, в каком их спросили у предиката",
    "  probe_via  -- по каждой попытке: out = кандидат лежит в ПРИЁМНИКЕ (первый цикл),",
    "                zone = кандидат взят прямо из вектора (второй цикл)",
    "  out_cell   -- что лежит в приёмнике ПОСЛЕ прогона (первое слово пары)",
    "  rng_after  -- состояние 0x702B44 ПОСЛЕ прогона; равно seed => жребий не тратился",
    "",
    "Что доказано: число попыток первого цикла (ровно count), сплошной перебор второго,",
    "КАЖДОЕ значение жребия (первые count строк probes и есть ответы sub_510C20), расход",
    "потока, и то, что в первом цикле кандидат пишется в приёмник ДО проверки.",
    "Что НЕ доказано: что проверяет настоящий предикат sub_55CB70 -- он подменён заглушкой;",
    "ширина следа по коду габарита снята отдельно дизассемблером (док draw_free_hex).",
)


def _self_check(emu: Emulator) -> None:
    """Не тот образ -- выйти с ошибкой, а не снять правдоподобную чушь."""
    probes = [
        (ENTRY, "558bec5356", "sub_515B80: push ebp; mov ebp,esp; push ebx; push esi"),
        (0x515B90, "c1f803", "sar eax,3 -- элемент вектора 8 байт"),
        (0x515BA1, "e87ab0ffff", "call 0x510c20 -- целочисленный жребий"),
        (0x515BB0, "890e", "mov [esi],ecx -- кандидат в приёмник ДО проверки"),
        (0x515BC4, "8b4024", "mov eax,[eax+0x24] -- слот 9, предикат"),
        (0x515BF5, "8d04f9", "lea eax,[ecx+edi*8] -- кандидат прямо из вектора"),
        (0x515C19, "c20c00", "ret 0xc -- НЕ НАШЛОСЬ"),
        (0x515C31, "c20c00", "ret 0xc -- НАШЛОСЬ"),
    ]
    for address, expected, what in probes:
        actual = bytes(emu.uc.mem_read(address, len(expected) // 2)).hex()
        if actual != expected:
            raise SystemExit(f"[{address:#x}] {actual} != {expected} ({what})")
        print(f"  [{address:#x}] {expected} -- {what}")
    modulus = emu.get_i32(RNG_MODULUS)
    if modulus != 0x7FFFFFFF:
        raise SystemExit(f"[{RNG_MODULUS:#x}] модуль генератора {modulus}, ждали 0x7FFFFFFF")
    print(f"  [{RNG_MODULUS:#x}] 0x7fffffff -- модуль целочисленного генератора из .data")


class Harness:
    """Подделанное окружение слота 8: зона, приёмник, таблица методов и заглушка предиката."""

    def __init__(self, emu: Emulator) -> None:
        self.emu = emu
        self.free = NO_FREE
        self.probes: list[int] = []
        self.via: list[str] = []
        emu.set_i32(RECEIVER, VTABLE)
        emu.set_i32(VTABLE + 0x24, PREDICATE)
        # По адресу заглушки должна стоять исполнимая инструкция: обработчик перехватывает
        # выборку, но байт всё равно обязан быть отображён и разбираем.
        emu.uc.mem_write(PREDICATE, b"\xc3")
        emu.stub(PREDICATE, self._predicate)

    def _predicate(self, machine: Emulator) -> int:
        """Слот 9 «клетка годится»: `__thiscall`, два аргумента на стеке, чистит их сам."""
        return_address = machine.read_stack(0)
        candidate = machine.read_stack(4)
        size_code = machine.read_stack(8)
        if size_code != SIZE_CODE:
            raise SystemExit(f"код габарита пришёл как {size_code}, а передавали {SIZE_CODE}")
        index = struct.unpack("<i", machine.uc.mem_read(candidate, 4))[0]
        self.probes.append(index)
        self.via.append("out" if candidate == OUT_PAIR else "zone")
        machine.set_reg("eax", 1 if index == self.free else 0)
        machine.set_reg("esp", machine.reg("esp") + PREDICATE_FRAME)
        return return_address

    def run(self, seed: int, count: int, free: int) -> dict[str, object]:
        """Один прогон: зона из `count` клеток, годной считается `free` (или ни одна)."""
        self.free = free
        self.probes = []
        self.via = []
        for index in range(count):
            # Первое слово элемента -- его номер, по нему заглушка и узнаёт клетку.
            # Второе -- метка, чтобы было видно, что оригинал копирует ОБА слова пары.
            self.emu.set_i32(ZONE_DATA + 8 * index, index)
            self.emu.set_i32(ZONE_DATA + 8 * index + 4, 1000 + index)
        self.emu.set_i32(VECTOR_HEADER, ZONE_DATA)
        self.emu.set_i32(VECTOR_HEADER + 4, ZONE_DATA + 8 * count)
        self.emu.set_i32(OUT_PAIR, -1)
        self.emu.set_i32(OUT_PAIR + 4, -1)
        self.emu.set_i32(RNG_STATE, seed)
        result = self.emu.run(
            start=ENTRY,
            stop=STOP,
            regs={"ecx": RECEIVER},
            stack=[VECTOR_HEADER, OUT_PAIR, SIZE_CODE],
            own_prologue=True,
        )
        return {
            "result": result & 0xFF,
            "probes": list(self.probes),
            "via": list(self.via),
            "out_cell": self.emu.get_i32(OUT_PAIR),
            "out_mark": self.emu.get_i32(OUT_PAIR + 4),
            "rng_after": self.emu.get_i32(RNG_STATE) & 0xFFFFFFFF,
        }


def _row(name: str, seed: int, count: int, free: int, run: dict[str, object]) -> tuple[str, ...]:
    return (
        name,
        str(seed),
        str(count),
        "none" if free == NO_FREE else str(free),
        str(run["result"]),
        ",".join(str(index) for index in run["probes"]),
        ",".join(run["via"]),
        str(run["out_cell"]),
        str(run["rng_after"]),
    )


def collect(harness: Harness) -> list[tuple[str, ...]]:
    rows: list[tuple[str, ...]] = []
    problems: list[str] = []

    def take(name: str, seed: int, count: int, free: int) -> dict[str, object]:
        run = harness.run(seed, count, free)
        rows.append(_row(name, seed, count, free, run))
        return run

    # Набор 1: все клетки заняты. Ждём 2*count опросов, из них первые count -- случайные.
    for seed in SEEDS:
        for count in SIZES:
            run = take("all_occupied", seed, count, NO_FREE)
            probes, via = run["probes"], run["via"]
            if len(probes) != 2 * count:
                problems.append(f"all_occupied seed={seed} count={count}: опросов {len(probes)}")
            if via[:count] != ["out"] * count or via[count:] != ["zone"] * count:
                problems.append(f"all_occupied seed={seed} count={count}: via {via}")
            if probes[count:] != list(range(count)):
                problems.append(f"all_occupied seed={seed} count={count}: хвост {probes[count:]}")
            if run["result"] != 0:
                problems.append(f"all_occupied seed={seed} count={count}: итог {run['result']}")

    # Набор 2: годна ровно одна клетка. Ждём ранний выход и её же в приёмнике.
    for seed in SEEDS:
        for count in SIZES:
            for free in sorted({0, count // 2, count - 1}):
                run = take("one_free", seed, count, free)
                if run["result"] != 1:
                    problems.append(f"one_free seed={seed} count={count} free={free}: итог 0")
                if run["probes"][-1] != free:
                    problems.append(
                        f"one_free seed={seed} count={count} free={free}: "
                        f"последний опрос {run['probes'][-1]}"
                    )
                if run["out_cell"] != free or run["out_mark"] != 1000 + free:
                    problems.append(
                        f"one_free seed={seed} count={count} free={free}: "
                        f"в приёмнике ({run['out_cell']}, {run['out_mark']})"
                    )

    # Набор 3: зона из ОДНОЙ клетки -- тратится ли жребий.
    for seed in SEEDS:
        for free in (NO_FREE, 0):
            run = take("single_cell", seed, 1, free)
            if run["rng_after"] != seed:
                problems.append(
                    f"single_cell seed={seed} free={free}: поток сдвинулся на {run['rng_after']}"
                )

    if problems:
        # ⛔ Не подгонять: сообщить, что оригинал повёл себя иначе, и не писать таблицу молча.
        for line in problems:
            print(f"РАСХОЖДЕНИЕ: {line}", file=sys.stderr)
        raise SystemExit(1)
    return rows


def write(name: str, header: tuple[str, ...], rows: list[tuple[str, ...]]) -> None:
    GOLD_DIR.mkdir(parents=True, exist_ok=True)
    path = GOLD_DIR / name
    with path.open("w", encoding="utf-8") as out:
        for line in COMMENT_HEADER:
            out.write(f"# {line}\n" if line else "#\n")
        out.write("\t".join(header) + "\n")
        for row in rows:
            out.write("\t".join(row) + "\n")
    print(f"{path.relative_to(GOLD_DIR.parents[3])}: {len(rows)} строк")


HEADER = (
    "set",
    "seed",
    "count",
    "free",
    "result",
    "probes",
    "probe_via",
    "out_cell",
    "rng_after",
)


def main() -> int:
    emu = Emulator()
    print(f"образ: {emu.path}")
    _self_check(emu)
    rows = collect(Harness(emu))
    write("spawn_cell_draw.tsv", HEADER, rows)
    return 0


if __name__ == "__main__":
    sys.exit(main())
