"""Снять золотую таблицу выходов кампании по ШИПНУТЫМ ДАННЫМ.

⚠️ **Это НЕ исполнение байтов оригинала.** Оригинал тут и не нужен: разведка
`docs/audit/recon-script-06-campaign.md` §5 п.1–2 прямо называет обе таблицы снимаемыми
данными, потому что весь вопрос «какой выход открыт» решается тремя проверками слота 9
(`sub_5498A0`), из которых две читают `levels.txt`, а третья — глобальный список
ЗАПРЕЩЁННЫХ уровней, пустой на старте новой игры.

Три доказанных разведкой свойства, ради которых таблица и существует:

* флага «уровень доступен» НЕТ. Есть `std::vector<std::string>` на `dword_70FD80/84/88` —
  список запрещённых; `sub_548F90` его не трогает ⇒ на новой игре он ПУСТ
  ([ПСК+ДИЗ] `sub_549CF0`, `sub_5498A0`);
* выход открыт, когда `exit_N` не пуста и не равна `none`, и целевой уровень не в списке
  запретов ([ПСК] `sub_5498A0`, проверки 2 и 3; проверка 1 — бит зоны на карте — живёт на
  уровне и в эту таблицу не входит);
* `episode` — просто int из колонки `levels.txt`, прогнанный через `istringstream >>`
  ([ПСК] `sub_54B930`), и единственный его писатель — `sub_54DD60`.

Плюс проверка целостности самой таблицы (та же §5 п.1): для каждой пары `(L, exit_i = M)`
у `M` обязана существовать колонка `entry_j`, равная `L`. На ней ловятся опечатки данных;
односторонние переходы (`reactor` -> `final`, шлюзы `*_temp`) она честно показывает нулём.

    python3 tools/gen_gold_level_gates.py [--game-dir DIR]

Выход — TSV в `crates/kdgame/oracle/gold/level_gates.tsv`, читает
`crates/kdgame/tests/unit/logic_pol_campaign.rs`.
"""

from __future__ import annotations

import argparse
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from kdr_env import GAME_DIR, env_dir  # noqa: E402
SCRIPTS = Path("Data_unpacked/kdr_scripts/Scripts")
GOLD = Path(__file__).resolve().parent.parent / "crates/kdgame/oracle/gold"

# Восемь пар exit_N/entry_N — столько слотов у спавнера (`spawner+4 … +99`, шаг 12 байт).
SLOTS = 8

# Литерал пустого слота. [ПСК] `sub_5498A0` сравнивает с ним явно, рядом с проверкой на
# пустую строку, поэтому обе формы значат одно и то же.
NO_EXIT = "none"


def read_table(path: Path) -> list[list[str]]:
    """Разбор шипнутой TSV ровно так, как её читает `logic::table::Table`: cp1251, `\\r\\n`,
    первая строка — заголовок, полностью пустые записи — разделители (в `levels.txt` они
    расставлены между эпизодами и смысла не несут)."""
    raw = path.read_bytes().decode("cp1251")
    rows = [line.split("\t") for line in raw.replace("\r\n", "\n").split("\n")]
    return [r for r in rows if any(cell.strip() for cell in r)]


class Levels:
    """`levels.txt` в объёме, который нужен слотам 9 и 11 спавнера."""

    def __init__(self, path: Path) -> None:
        rows = read_table(path)
        head = [cell.strip() for cell in rows[0]]
        self.order: list[str] = []
        self.episode: dict[str, int] = {}
        self.exits: dict[str, list[str]] = {}
        self.entries: dict[str, list[str]] = {}
        for row in rows[1:]:
            cell = dict(zip(head, row))
            name = cell["level"].strip()
            if not name:
                continue
            self.order.append(name)
            self.episode[name] = int(cell["episode"].strip())
            self.exits[name] = [cell[f"exit_{i + 1}"].strip() for i in range(SLOTS)]
            self.entries[name] = [cell[f"entry_{i + 1}"].strip() for i in range(SLOTS)]

    def is_open(self, level: str, slot: int, blocked: set[str]) -> bool:
        """[ПСК] `sub_5498A0`, проверки 2 и 3 — та часть, которая не смотрит на карту."""
        destination = self.exits[level][slot]
        if destination == "" or destination == NO_EXIT:
            return False
        return destination not in blocked

    def reciprocal(self, level: str, slot: int) -> str:
        """Есть ли у цели колонка `entry_j`, равная `level`. `-` для пустого слота."""
        destination = self.exits[level][slot]
        if destination == "" or destination == NO_EXIT:
            return "-"
        if destination not in self.entries:
            return "0"
        return "1" if level in self.entries[destination] else "0"


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--game-dir", type=Path, default=None)
    args = ap.parse_args()

    if args.game_dir is None:
        args.game_dir = env_dir(GAME_DIR)
    path = args.game_dir / SCRIPTS / "levels.txt"
    if not path.is_file():
        print(f"нет {path}", file=sys.stderr)
        return 1
    levels = Levels(path)

    # ⭐ Список запретов на старте новой игры ПУСТ — это и есть блокирующий ответ разведки
    # (`recon-script-06` §4.1). Таблица снимается именно в этом состоянии.
    blocked: set[str] = set()

    GOLD.mkdir(parents=True, exist_ok=True)
    out = GOLD / "level_gates.tsv"
    lines = [
        "# Выходы кампании при ПУСТОМ списке запрещённых уровней — состояние новой игры.",
        "# Снято tools/gen_gold_level_gates.py по Scripts/levels.txt; оригинал не исполнялся.",
        "# open: слот 9 sub_5498A0 без проверки 1 (бит зоны на карте живёт на уровне).",
        "# reciprocal: есть ли у цели entry_j == этот уровень; `-` = слот пуст.",
        "level\tepisode\tslot\tdestination\topen\treciprocal",
    ]
    for level in levels.order:
        for slot in range(SLOTS):
            destination = levels.exits[level][slot] or NO_EXIT
            lines.append(
                f"{level}\t{levels.episode[level]}\t{slot + 1}\t{destination}\t"
                f"{int(levels.is_open(level, slot, blocked))}\t{levels.reciprocal(level, slot)}"
            )
    out.write_text("\n".join(lines) + "\n", encoding="utf-8")

    rows = len(lines) - 5
    named = sum(1 for line in lines[5:] if line.split("\t")[4] == "1")
    one_way = sum(1 for line in lines[5:] if line.split("\t")[5] == "0")
    print(f"{out}: {len(levels.order)} уровней, {rows} слотов, {named} открытых выходов, "
          f"{one_way} без обратной колонки entry")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
