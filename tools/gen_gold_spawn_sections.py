#!/usr/bin/env python3
"""Снять золотую таблицу ПОРЯДКА СЕКЦИЙ расстановки, ИСПОЛНИВ байты `kdgame.exe`.

Ради чего. Таблица `Scripts/Spawn/<уровень>.txt` держит три секции — люди, техника, торговцы, —
и порт до сих пор обходил их в порядке СТРОК ФАЙЛА. Оригинал обходит их в порядке ВЫЗОВОВ:
три подряд идущих `call` в `sub_549BC0`. Утверждение «порядок такой-то» чтением дизассемблера
не закрывается: тест, написанный по нашему ЧТЕНИЮ инструкций, подтвердит и неверно прочитанную
инструкцию — перепутанные адреса вызываемых или пропущенная ветка выглядят одинаково правдоподобно
и в псевдокоде, и в пересказе. Здесь читать нечего: байты исполняются, а порядок записывают
заглушки в тот момент, когда до них реально дошло исполнение
(приём — `crates/kdgame/oracle/EMULATOR-ORACLE.md`).

Как снимается. Три инструкции `call` (`0x549C89`, `0x549C93`, `0x549C9D`) подменяются заглушками:
каждая дописывает имя своей секции в список, снимает со стека два аргумента (`push edi`,
`push esi` перед вызовом — вызываемая функция чистит их сама, значит и заглушка обязана) и
возвращает адрес следующей инструкции, то есть `адрес + 5`. Исполняется диапазон
`0x549C80 .. 0x549CA2`; между вызовами лежат только `push`/`lea`/`mov` в кадр, ничего не
разыменовывается, поэтому вход в середину функции безопасен.

    .venv-emu/bin/python tools/gen_gold_spawn_sections.py

Выход — `crates/kdgame/oracle/gold/spawn_section_order.tsv`, читает
`crates/kdgame/tests/unit/oracle_spawn_sections.rs`.

Что таблица доказывает, а что нет.

Исполнением доказан ПОРЯДОК вызовов. Соответствие «адрес вызываемого -> имя секции» исполнением
не снимается, оно установлено отдельно и закрыто:

* `[ДИЗ]` `sub_54D270` ссылается на строку `'TraderXlsSpawner: '` (`0x692A4C`) — это ТОРГОВЦЫ,
  прямое доказательство;
* `[ДИЗ]` `sub_54C000` и `sub_54E3B0` оба ссылаются на `'HumanXlsSpawner: '` (`0x6928F8` и
  `0x692A10`), то есть строка их НЕ различает: это методы одного класса, а не отдельный
  спавнер техники;
* `[ДИЗ]` различает их список вызываемых: `sub_54C000` зовёт `sub_53C760` (разбор предметной
  ячейки), `sub_54E3B0` — не зовёт. `[ДАН]` Семь предметных колонок (`hands`, `implants`,
  `backpack`, `body`, `head`, `knee_left`, `knee_right`) есть только у секции людей; у секции
  техники их нет ни на одной карте. ⇒ `sub_54C000` = люди, и по исключению `sub_54E3B0` = техника.

Ветки, в которой секция пропускается, у функции нет: `[ДИЗ]` на участке `0x549BC0..0x549C80`, от
конструирования трёх объектов секций до самих вызовов, нет ни одного условного перехода — три
объекта строятся подряд (`0x549C52`, `0x549C65`, `0x549C78`), три вызова идут прямой линией.
Поэтому запуск с середины (`0x549C80`) не прячет пропущенную секцию.
"""

from __future__ import annotations

import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

from emu_oracle import Emulator  # noqa: E402

GOLD_DIR = Path(__file__).resolve().parent.parent / "crates/kdgame/oracle/gold"

#: Участок `sub_549BC0`, где идут три вызова секций подряд.
SLAB = (0x549C80, 0x549CA2)

#: Адрес инструкции `call` -> имя секции, которую этот вызываемый расставляет.
#: Ключ — адрес САМОГО `call`, а не того, кого он зовёт: `Emulator.stub` подменяет инструкцию.
CALL_SITES = {
    0x549C89: "vehicles",  # call 0x54e3b0
    0x549C93: "people",  # call 0x54c000
    0x549C9D: "traders",  # call 0x54d270
}

#: Длина `call rel32` — с неё продолжается исполнение после заглушки.
CALL_LENGTH = 5

#: Перед каждым вызовом лежат два `push` (`push edi`, `push esi`). Вызываемая функция снимает их
#: сама, поэтому заглушка обязана сделать то же, иначе стек уползёт.
PUSHED_ARGUMENTS = 8


#: Шапка таблицы: каждая строка выводится с ведущим `#`, иначе тест примет её за данные.
#: Таблицу нельзя читать в отрыве от генератора, поэтому здесь же сказано, что она доказывает.
COMMENT_HEADER = (
    "снято ИСПОЛНЕНИЕМ байтов kdgame.exe -- tools/gen_gold_spawn_sections.py",
    "",
    "Исполнением доказан ПОРЯДОК вызовов секций в sub_549BC0, не более того.",
    "Имена секций установлены отдельно: [ДИЗ] sub_54D270 ссылается на 'TraderXlsSpawner: '",
    "(0x692A4C) -- торговцы; sub_54C000 и sub_54E3B0 обе ссылаются на 'HumanXlsSpawner: '",
    "(0x6928F8, 0x692A10) и строкой НЕ различаются, но sub_54C000 зовёт sub_53C760 (разбор",
    "предметной ячейки), а sub_54E3B0 -- нет; [ДАН] семь предметных колонок есть только у",
    "секции людей ⇒ sub_54C000 = люди, по исключению sub_54E3B0 = техника.",
    "Пропустить секцию функции нечем: [ДИЗ] на 0x549BC0..0x549C80 нет ни одного условного",
    "перехода -- три объекта секций строятся подряд, три вызова идут прямой линией.",
)


def _self_check(emu: Emulator) -> None:
    """Не тот образ -- выйти с ошибкой, а не снять правдоподобную чушь."""
    probes = [
        (0x549C80, "5756", "sub_549BC0: push edi; push esi -- аргументы всех трёх вызовов"),
        (0x549C89, "e822470000", "call 0x54e3b0 -- секция техники"),
        (0x549C93, "e868230000", "call 0x54c000 -- секция людей"),
        (0x549C9D, "e8ce350000", "call 0x54d270 -- секция торговцев"),
        (0x549CA2, "8d4dc4", "0x549CA2: lea ecx,[ebp-0x3c] -- за границей участка"),
    ]
    for address, expected, what in probes:
        actual = bytes(emu.uc.mem_read(address, len(expected) // 2)).hex()
        if actual != expected:
            raise SystemExit(f"[{address:#x}] {actual} != {expected} ({what})")
        print(f"  [{address:#x}] {expected} -- {what}")


def section_rows(emu: Emulator) -> list[tuple[str, ...]]:
    """Прогнать участок и записать секции в том порядке, в каком до них дошло исполнение."""
    visited: list[tuple[int, str]] = []

    def _make_stub(address: int, section: str):
        def _stub(machine: Emulator) -> int:
            visited.append((address, section))
            machine.set_reg("esp", machine.reg("esp") + PUSHED_ARGUMENTS)
            return address + CALL_LENGTH

        return _stub

    for address, section in CALL_SITES.items():
        emu.stub(address, _make_stub(address, section))

    emu.run(start=SLAB[0], stop=SLAB[1])

    return [
        (str(position), section, f"{address:#x}")
        for position, (address, section) in enumerate(visited)
    ]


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


def main() -> int:
    emu = Emulator()
    print(f"образ: {emu.path}")
    _self_check(emu)
    rows = section_rows(emu)
    for row in rows:
        print("  " + "\t".join(row))
    if len(rows) != len(CALL_SITES):
        # Проверка ДО записи: неполная таблица не должна остаться на диске. Иначе она выглядит
        # доказательством, не будучи им, — ровно тот исход, ради которого генератор и писался.
        # Не подгонять диапазон под ожидание: сообщить, что участок отработал иначе.
        print(
            f"ВНИМАНИЕ: сработало {len(rows)} заглушек из {len(CALL_SITES)} — "
            "участок исполнился не так, как ожидалось; таблица НЕ записана",
            file=sys.stderr,
        )
        return 1
    write("spawn_section_order.tsv", ("position", "section", "call_site"), rows)
    return 0


if __name__ == "__main__":
    sys.exit(main())
