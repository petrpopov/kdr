"""Снять золотые таблицы боевого режима (`sub_5C38F0` / `sub_576A80`) по ШИПНУТЫМ ДАННЫМ.

⚠️ **Это НЕ исполнение байтов оригинала**, в отличие от `gen_gold_cursor.py` и `gen_gold_m7.py`.
Причина названа прямо: предикат `sub_576A80` спрашивает `_STL::map`-ы объекта `EnemyDetector`,
которые набивает загрузчик `sub_576C80` через файловую систему игры и её же разборщик таблиц.
Чтобы исполнить предикат байтами, пришлось бы поднять в эмуляторе весь этот путь; голова
предиката при этом всё равно осталась бы той же, что здесь.

Поэтому таблицы снимаются ДАННЫМИ по алгоритму, снятому дизассемблером
(`docs/audit/recon-combat-mode-k1-k3.md`, §2): независимая реализация на python поверх шипнутых
`Scripts/Logic/alignment.txt`, `Scripts/Spawn/ai.txt` и 31 файла `Scripts/Spawn/<уровень>.txt`.
Ценность та же, что у любого голдена этого проекта: числа посчитаны НЕ портом, и порт обязан
совпасть с ними бит-в-бит.

Три доказанных дизассемблером свойства, ради которых таблица и существует:

* id фракций раздаются **с единицы** ([ДИЗ] `0x576360 mov dword ptr [ecx+0x40], 1`). При раздаче
  с нуля `player` — первая строка файла — получил бы `0`, и проверка `pid == 0` в `sub_576A80`
  погасила бы боевой режим НАВСЕГДА;
* сравнение одностороннее: `enemies[ id["player"] ].contains(id[X])` ([ДИЗ] `0x576BA0..0x576BE5`);
* пустой список врагов у `player` даёт `false` до всякого поиска ([ДИЗ] `0x576BB1`).

    python3 tools/gen_gold_combat_mode.py [--game-dir DIR]

Выход — TSV в `crates/kdgame/oracle/gold/`, читает `crates/kdgame/tests/scene/oracle_combat_mode.rs`.
"""

from __future__ import annotations

import argparse
import os
import sys
from pathlib import Path

DEFAULT_GAME_DIR = Path("/Volumes/T7/Games/ParadiseCrackedRemaster")
SCRIPTS = Path("Data_unpacked/kdr_scripts/Scripts")
GOLD = Path(__file__).resolve().parent.parent / "crates/kdgame/oracle/gold"

# Уровни, которых в поставке нет: песочница разработчика. Тот же отсев, что у
# `crates/kdgame/tests/common/shipped_corpus.rs`, и по той же причине — иначе золотые числа
# зависели бы от рабочего каталога человека.
NON_SHIPPED = {"h_sandbox"}

# `sub_575330` отбрасывает имя фракции, равное пустой строке или литералу `none`, ДО обращения
# к карте ([ПСК] `!sub_4048D0(v37, byte_6820FC) && !sub_4048D0(v37, "none")`). `sub_576A80`
# такого отсева не делает — но `map::operator[]` на отсутствующем ключе вернёт 0, а нулевой id
# ни в один список врагов не попадает, поэтому исход тот же.
NO_FACTION = {"", "none"}


def read_table(path: Path) -> list[list[str]]:
    """Разбор шипнутой TSV ровно так, как её читает `logic::table::Table`: cp1251, `\\r\\n`,
    первая строка — заголовок, полностью пустые записи — разделители."""
    raw = path.read_bytes().decode("cp1251")
    rows = [line.split("\t") for line in raw.replace("\r\n", "\n").split("\n")]
    return [r for r in rows if any(cell.strip() for cell in r)]


def split_list(cell: str) -> list[str]:
    """Ячейка `enemies`/`friends`. Литерал `none` — ПУСТОЙ список, а не список из одного имени."""
    if cell == "none":
        return []
    return cell.split()


class Alignment:
    """`EnemyDetector` в объёме, который нужен `sub_576A80`."""

    def __init__(self, path: Path) -> None:
        rows = read_table(path)
        self.order: list[str] = []
        self.ids: dict[str, int] = {}
        self.enemies: dict[int, set[int]] = {}
        self.friends: dict[int, set[int]] = {}
        raw: list[tuple[str, list[str], list[str]]] = []
        # [ДИЗ] 0x576360: счётчик стартует с 1, не с 0.
        next_id = 1
        for row in rows[1:]:
            subteam = row[0]
            if subteam not in self.ids:
                self.ids[subteam] = next_id
                next_id += 1
                self.order.append(subteam)
            raw.append((subteam, split_list(row[1]), split_list(row[2])))
        # Второй проход: имена в списках врагов/друзей могут ссылаться на строки, которых в
        # файле нет вовсе (`samlee` называет `bar_guard`, `paladins` — `police`). `operator[]`
        # оригинала ВСТАВЛЯЕТ такой ключ со значением 0, поэтому неизвестное имя получает id 0
        # и не совпадает ни с одной настоящей фракцией.
        for subteam, enemies, friends in raw:
            sid = self.ids[subteam]
            self.enemies[sid] = {self.ids.get(name, 0) for name in enemies}
            self.friends[sid] = {self.ids.get(name, 0) for name in friends}

    def force_id(self, subteam: str) -> int:
        return self.ids.get(subteam, 0)

    def is_player_enemy_faction(self, subteam: str) -> bool:
        """`sub_576A80` без части про сторону сущности: чистая работа по картам."""
        pid = self.force_id("player")
        if pid == 0:  # [ДИЗ] 0x576B?? -- «фракции player нет» гасит режим целиком
            return False
        enemies = self.enemies.get(pid, set())
        if not enemies:  # [ДИЗ] 0x576BB1 cmp dword [eax+4], 0
            return False
        return self.force_id(subteam) in enemies


def hostile_to_player(team: str, subteam: str, alignment: Alignment) -> bool:
    """`sub_576A80(EnemyDetector, entity)` целиком, в терминах шипнутых колонок.

    `team` -> код стороны, который движок кладёт в `entity+8`: `player` = 4, `enemy` = 2,
    `civilian` = 8. Сторона 4 отсекается первой строкой предиката; всё остальное идёт через
    фракцию. Строки без стороны (`none`, пусто — техника и торговцы) фракции не имеют вовсе:
    у них нет «мозга», и оригинал уводит их в ветку ЛИЧНЫХ СЧЁТОВ (`EnemyDetector+0x44`),
    пустую на свежем уровне.
    """
    if team == "player":
        return False
    if team not in ("enemy", "civilian"):
        return False
    if subteam in NO_FACTION:
        return False
    return alignment.is_player_enemy_faction(subteam)


def load_ai(path: Path) -> dict[str, str]:
    """`label` -> `subteam` из `Scripts/Spawn/ai.txt`."""
    rows = read_table(path)
    return {row[0]: row[2] for row in rows[1:]}


def spawn_rows(path: Path) -> list[tuple[str, str, str]]:
    """`(section, label, team)` по одному файлу расстановки.

    Секции разделены строкой, которая ЭХОМ повторяет заголовок: её ячейка `people` несёт
    `vehicles` или `traders`. У секции `traders` колонки `team` нет вовсе.
    """
    rows = read_table(path)
    header = rows[0]
    label_at = header.index("label")
    team_at = header.index("team")
    section = "people"
    out: list[tuple[str, str, str]] = []
    for row in rows[1:]:
        if len(row) > label_at and row[label_at] == "label":
            section = row[0]
            continue
        label = row[label_at] if len(row) > label_at else ""
        team = row[team_at] if len(row) > team_at else ""
        out.append((section, label, team))
    return out


def write(name: str, header: tuple[str, ...], rows: list[tuple[str, ...]]) -> None:
    GOLD.mkdir(parents=True, exist_ok=True)
    path = GOLD / name
    with path.open("w", encoding="utf-8", newline="\n") as fh:
        fh.write(
            "# снято по ШИПНУТЫМ ДАННЫМ алгоритмом из дизассемблера "
            "-- tools/gen_gold_combat_mode.py\n"
        )
        fh.write("\t".join(header) + "\n")
        for row in rows:
            fh.write("\t".join(row) + "\n")
    print(f"{path.relative_to(GOLD.parent.parent.parent.parent)}: {len(rows)} строк")


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--game-dir", type=Path, default=None)
    args = ap.parse_args()
    game_dir = args.game_dir or Path(os.environ.get("KDR_GAME_DIR", DEFAULT_GAME_DIR))
    scripts = game_dir / SCRIPTS
    if not scripts.is_dir():
        print(f"нет каталога скриптов: {scripts}", file=sys.stderr)
        return 2

    alignment = Alignment(scripts / "Logic/alignment.txt")
    ai = load_ai(scripts / "Spawn/ai.txt")

    # 1. Фракции: id, врагом ли игроку. Плюс два имени, которых в файле нет, — чтобы голден
    #    сторожил и поведение `operator[]` на неизвестном ключе.
    faction_rows: list[tuple[str, ...]] = []
    for subteam in alignment.order:
        faction_rows.append(
            (
                subteam,
                str(alignment.force_id(subteam)),
                "1" if alignment.is_player_enemy_faction(subteam) else "0",
            )
        )
    for unknown in ("none", "net_takoy"):
        faction_rows.append((unknown, "0", "0"))
    write(
        "combat_hostile_faction.tsv",
        ("subteam", "force_id", "hostile_to_player"),
        faction_rows,
    )

    # 2. Каждая шипнутая расстановка: враждебна ли она игроку по предикату оригинала.
    #    Пишется агрегат по (уровень, секция, team, subteam) — таблица построчно была бы на
    #    4000 строк и ничего сверх этого не сторожила бы.
    bucket: dict[tuple[str, str, str, str], int] = {}
    per_level: dict[str, int] = {}
    levels: list[str] = []
    for path in sorted((scripts / "Spawn").glob("*.txt")):
        level = path.stem
        if level == "ai" or level in NON_SHIPPED or level.startswith("._"):
            continue
        levels.append(level)
        per_level[level] = 0
        for section, label, team in spawn_rows(path):
            subteam = ai.get(label, "")
            hostile = hostile_to_player(team, subteam, alignment)
            key = (level, section, team, subteam)
            bucket[key] = bucket.get(key, 0) + 1
            if hostile:
                per_level[level] += 1

    placement_rows = [
        (
            level,
            section,
            team or "-",
            subteam or "-",
            str(count),
            "1" if hostile_to_player(team, subteam, alignment) else "0",
        )
        for (level, section, team, subteam), count in sorted(bucket.items())
    ]
    write(
        "combat_hostile_placements.tsv",
        ("level", "section", "team", "subteam", "count", "hostile_to_player"),
        placement_rows,
    )

    # 3. Итог: боевой режим на входе в уровень. `sub_5C38F0` — это «есть ли хоть одна» по
    #    таблице выше, без всякой видимости.
    write(
        "combat_mode_at_load.tsv",
        ("level", "hostile_placements", "combat_mode"),
        [
            (level, str(per_level[level]), "1" if per_level[level] > 0 else "0")
            for level in levels
        ],
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
