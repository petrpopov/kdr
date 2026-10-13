#!/usr/bin/env python3
"""Снять золотую таблицу ИМЁН кампании ДАННЫМИ из `Scripts/acts/*.act`.

⚠️ **Это НЕ исполнение байтов оригинала**, ровно как `gen_gold_act_tokens.py`. Здесь и не может
быть исполнения: имена объявляют не байты `kdgame.exe`, а шипнутые скрипты. Дизассемблер сказал
про эти имена другое — КАК движок их хранит:

* одно пространство имён на всю кампанию: ни у таблицы имён (`dword_71132C`, отсортированный
  вектор пар `string → ptr`), ни у реестра живых объектов (вектор сервера `+0x74`, индекс
  `id & 0xFFFFFF`) нет поля «вид», различить виды можно только по vtable объекта
  (`docs/audit/recon-script-07-object-registry.md` §2.4);
* ключ приводится к нижнему регистру в таблице имён — [ДИЗ] `0x5CA330`, цикл
  `movsx ecx, byte [esi]` / `call [0x6812a8]` (`tolower`) / `mov [edi], al` — и НЕ приводится в
  таблице «имя → id» сервера ([ДИЗ] в `0x5CAB90..0x5CAC77` вызова `[0x6812a8]` нет вовсе);
* одно имя, объявленное дважды, оставляет ДВА живых объекта: владелец объекта — реестр, куда его
  кладёт `sub_5CA620` с `AddRef` сразу после `operator new` [ПСК 0x5CA620, 0x620130].

Отсюда и ценность таблицы: она меряет то единственное, что от этого устройства наблюдаемо в
поставке — сколько имён кампания объявляет, какие из них объявлены дважды и какими видами. Порт
обязан совпасть по всем трём числам, иначе его пространство имён устроено иначе, чем у оригинала.

Разбор — `docs/audit/recon-script-07-object-registry.md` §1 (таблица четырёх дубликатов) и §6.

    python3 tools/gen_gold_act_names.py [--acts PATH]

Выход — TSV в `crates/kdgame/oracle/gold/act_names.tsv`: 562 строки, по одной на объявление, в том
порядке, в каком их видит движок (файлы отсортированы `std::sort`, внутри файла — сверху вниз).

⚠️ Про число триггеров. Здесь их 177 `trigger` + 135 `strigger` = 312, а `recon-script-02` §5
называет 313 (178 + 135): та цифра снята текстовым счётом по файлам, две трети которых
закомментированы. Настоящий разбор комментариев даёт 177, и с ним сходится парсер порта.

⚠️ Про семантику комментариев — это ИЗМЕРЕНО на байтах, не соглашение. Лексер оригинала ест
блочные комментарии: `nextToken` (`sub_5FDF70`, слот 0 vtable `ActScriptLexer` `0x699514`)
шлёт символ `/` в `mWS` (`sub_5FDE00`), тот в `mSLASH` (`sub_5FBDA0`, `0x5FBDA0`); `/*` —
правило содержимого `sub_5FD000` (переводы строк ВНУТРИ комментария, `match("*/")` в конце,
слот vtable +48 = `CharScanner::match(const char*)`) и ни одного токена на выходе; `//` —
до конца строки, тоже без токена. Поэтому 35 из 53 шипнутых файлов (целиком завёрнутых в
`/* … */`; стоковые оригиналы в `PowerOfLawMissions/Scripts/acts/` — открытый текст, ремейк
завернул их сам) не дают движку ни одного объявления — «18 файлов с живыми объявлениями»
в шапке TSV ниже это измерение, а не вера. Живые 18 файлов замкнуты: ни одна ссылка в них
не указывает на имя из мёртвых (тест порта `the_shipped_campaign_has_no_dangling_names_at_all`),
а «враждебность Синдиката» из кейса 22.09 идёт через живой `_syndicate.act:3`
(`kill_deny`), не через мёртвый `lower.act:86` (`syndicate_under_attack`).
"""

from __future__ import annotations

import argparse
import collections
import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from kdr_env import GAME_DIR, env_dir  # noqa: E402

ACTS_UNDER_GAME = "Data_unpacked/kdr_scripts/Scripts/acts"
GOLD = Path(__file__).resolve().parent.parent / "crates/kdgame/oracle/gold"

# Якоря самопроверки: четыре живых дубликата из §1 отчёта R7, с файлами и строками, снятые
# ЧЕЛОВЕКОМ. Разошёлся разбор с ними — падать, а не подгонять таблицу.
ANCHOR_DUPLICATES = {
    "jerom_join": (("counter", "__sys.act", 8), ("quest", "__sys.act", 147)),
    "big_bob_join": (("counter", "__sys.act", 14), ("quest", "__sys.act", 287)),
    "kill_lil": (("strigger", "__sys.act", 169), ("strigger", "_trade_co.act", 16)),
    "oilrill_in_team": (
        ("strigger", "__sys.act", 376),
        ("counter", "_rejoining.act", 19),
    ),
}
EXPECTED_DECLARATIONS = 562
EXPECTED_NAMES = 558  # §2.7: «все 558 имён живых файлов»
EXPECTED_LIVE_FILES = 18  # §6: «18 живых файлов»

IDENT = re.compile(r"[A-Za-z_][A-Za-z_0-9]*")
# Виды объявлений, у которых есть своё ключевое слово. Седьмой формы нет: именованный акт
# пишется без него, `имя = <акт>.` (токены 4 `ACT_DEFINE` + 127 `EQUALS`, R2 §2.8).
KEYWORDS = ("counter", "condition", "trigger", "strigger", "quest", "task")


def strip_comments(text: str) -> str:
    """`/* */` и `//` — пробелами, чтобы номера строк и позиции не поехали.

    Две трети шипнутых файлов закомментированы целиком; без этого шага в таблицу попали бы
    объявления, которых движок не видит. Семантика — контракт лексера оригинала, измеренный
    дизассемблированием (`mSLASH` = `sub_5FBDA0` @ `0x5FBDA0`, см. докстринг модуля): `/* … */`
    до ПЕРВОГО `*/` (не вложенный, переводы строк внутри), `//` — до конца строки.
    """
    out: list[str] = []
    i = 0
    n = len(text)
    while i < n:
        if text.startswith("/*", i):
            end = text.find("*/", i + 2)
            end = n if end < 0 else end + 2
            out.append(re.sub(r"[^\n]", " ", text[i:end]))
            i = end
        elif text.startswith("//", i):
            end = text.find("\n", i)
            end = n if end < 0 else end
            out.append(" " * (end - i))
            i = end
        else:
            out.append(text[i])
            i += 1
    return "".join(out)


def scan(text: str, file: str) -> list[tuple[str, str, str, int]]:
    """Объявления одного файла: `(имя, вид, файл, строка)` сверху вниз.

    Разбор верхнего уровня, а не полная грамматика: движок читает поток объявлений, каждое из
    которых закрывается `.` или `;` вне скобок. Тело квеста само содержит `;` (`depends_on : …;`),
    поэтому у квеста терминатор только `.`; у счётчика, наоборот, только `;`.
    """
    n = len(text)
    decls: list[tuple[str, str, str, int]] = []

    def skip_ws(i: int) -> int:
        while i < n and text[i].isspace():
            i += 1
        return i

    def skip_to(i: int, terminators: str) -> int:
        depth = 0
        while i < n:
            char = text[i]
            if char == "(":
                depth += 1
            elif char == ")":
                depth -= 1
            elif depth == 0 and char in terminators:
                return i + 1
            i += 1
        return i

    i = 0
    while True:
        i = skip_ws(i)
        if i >= n:
            return decls
        head = IDENT.match(text, i)
        if head is None:
            i += 1
            continue
        line = text.count("\n", 0, i) + 1
        word = head.group(0)
        if word in KEYWORDS:
            after = skip_ws(head.end())
            # `counter disabled X;` -- модификатор, а не имя (токен 114, в данных 0 раз).
            if word == "counter" and text.startswith("disabled", after):
                tail = after + len("disabled")
                if IDENT.match(text, tail) is None:
                    after = skip_ws(tail)
            name = IDENT.match(text, after)
            if name is None:
                i = skip_to(i, ".;")
                continue
            decls.append((name.group(0), word, file, line))
            terminators = ";" if word == "counter" else "." if word == "quest" else ".;"
            i = skip_to(name.end(), terminators)
        else:
            after = skip_ws(head.end())
            if after < n and text[after] == "=":
                decls.append((word, "act", file, line))
                i = skip_to(after + 1, ".;")
            else:
                i = skip_to(i, ".;")


def check_case(decls: list[tuple[str, str, str, int]], texts: dict[str, str]) -> list[str]:
    """Наблюдаемо ли в поставке, что оригинал приводит к нижнему регистру НЕ везде?

    Возвращает имена, написанные не в нижнем регистре.

    ⚠️ Отчёт R7 §2.7 пишет: «в шипнутых данных все 558 имён живых файлов написаны в нижнем
    регистре». Это НЕВЕРНО: 12 имён из `_doors.act` несут заглавные (`police_dept_FField`,
    `science_Door_01`, …). Вывод отчёта тем не менее держится, но по другой причине, и её и
    проверяет эта функция: **ни одно объявленное имя не написано в кампании двумя способами**.
    Пока это так, регистронезависимый порт и регистрозависимая таблица `sub_5CAB90` дают на
    шипнутых данных один и тот же результат.

    Идентификаторы, которые НЕ являются объявленными именами, сюда не входят намеренно: `Door_08`
    в `on_use(Door_08)` и `door_08` в `open(door_08)` — это sys_id объектов двух РАЗНЫХ уровней,
    их разрешает игра, а не реестр скриптов.
    """
    spellings: dict[str, set[str]] = {}
    for name, _, _, _ in decls:
        spellings.setdefault(name.lower(), set()).add(name)
    split = {key: sorted(found) for key, found in spellings.items() if len(found) > 1}
    if split:
        raise SystemExit(f"одно имя объявлено в разном регистре: {split}")

    for file, text in texts.items():
        for token in IDENT.finditer(text):
            written = token.group(0)
            declared = spellings.get(written.lower())
            if declared is not None and written not in declared:
                line = text.count("\n", 0, token.start()) + 1
                raise SystemExit(
                    f"{file}:{line}: имя {written!r} объявлено как {sorted(declared)!r}. "
                    "Регистр стал наблюдаем: у оригинала таблица имён приводит к нижнему "
                    "регистру, а таблица «имя → id» сервера — нет, и порт обязан их развести."
                )

    return sorted(name for name, _, _, _ in decls if name != name.lower())


def selfcheck(decls: list[tuple[str, str, str, int]]) -> None:
    """Всё, что расходится с замером человека, — падение, а не правка числа."""
    if len(decls) != EXPECTED_DECLARATIONS:
        raise SystemExit(
            f"объявлений {len(decls)}, ожидалось {EXPECTED_DECLARATIONS}. "
            "Это НАХОДКА: разобраться, а не подгонять."
        )

    seen = collections.Counter(name.lower() for name, _, _, _ in decls)
    if len(seen) != EXPECTED_NAMES:
        raise SystemExit(f"различных имён {len(seen)}, отчёт обещал {EXPECTED_NAMES}")

    live = {file for _, _, file, _ in decls}
    if len(live) != EXPECTED_LIVE_FILES:
        raise SystemExit(f"файлов с объявлениями {len(live)}, отчёт обещал {EXPECTED_LIVE_FILES}")

    found: dict[str, tuple] = {}
    for name, kind, file, line in decls:
        if seen[name.lower()] > 1:
            found.setdefault(name.lower(), ())
            found[name.lower()] += ((kind, file, line),)
    if found != ANCHOR_DUPLICATES:
        raise SystemExit(
            f"дубликаты разошлись с якорями §1 отчёта.\nразбор: {found}\nякоря:  {ANCHOR_DUPLICATES}"
        )


def write(path: Path, provenance: list[str], header: tuple[str, ...], rows: list[tuple[str, ...]]) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    with path.open("w", encoding="utf-8", newline="\n") as handle:
        for line in provenance:
            handle.write(f"# {line}\n")
        handle.write("\t".join(header) + "\n")
        for row in rows:
            handle.write("\t".join(row) + "\n")
    print(f"crates/kdgame/oracle/gold/{path.name}: {len(rows)} строк")


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--acts", type=Path, default=None)
    parser.add_argument(
        "--date",
        default="2026-08-18",
        help="дата снятия в шапке TSV (по умолчанию — день, когда таблица заведена)",
    )
    args = parser.parse_args()
    if args.acts is None:
        args.acts = env_dir(GAME_DIR) / ACTS_UNDER_GAME
    if not args.acts.is_dir():
        print(f"нет каталога скриптов: {args.acts}", file=sys.stderr)
        return 2

    # Порядок файлов — тот же `std::sort` по имени, которым движок сортирует листинг каталога
    # перед разбором (`sub_5C8420`); от него зависит, какое объявление дубликата второе.
    files = sorted(path for path in args.acts.glob("*.act") if not path.name.startswith("._"))
    texts = {
        path.name: strip_comments(path.read_bytes().decode("cp1251")) for path in files
    }
    decls: list[tuple[str, str, str, int]] = []
    for path in files:
        decls.extend(scan(texts[path.name], path.name))

    selfcheck(decls)
    mixed = check_case(decls, texts)
    kinds = collections.Counter(kind for _, kind, _, _ in decls)
    seen = collections.Counter(name.lower() for name, _, _, _ in decls)

    write(
        GOLD / "act_names.tsv",
        [
            "снято ДАННЫМИ из шипнутых Scripts/acts/*.act, а НЕ исполнением байтов "
            "-- tools/gen_gold_act_names.py",
            f"источник: {len(files)} файлов КДР, из них {EXPECTED_LIVE_FILES} с живыми "
            f"объявлениями; дата снятия {args.date}",
            "комментарии -- контракт лексера оригинала, измерен дизассемблированием: /* … */ "
            "до первого */ и // до конца строки (mSLASH sub_5FBDA0 @ 0x5FBDA0, nextToken "
            "sub_5FDF70); 35 из 53 файлов завёрнуты целиком и не дают ни одной строки",
            "разбор -- docs/audit/recon-script-07-object-registry.md §1 (четыре дубликата) и §6",
            f"{len(decls)} объявлений, {len(seen)} различных имён, "
            f"{len(decls) - len(seen)} повторно объявленных имени",
            "по видам: " + ", ".join(f"{kind} {count}" for kind, count in sorted(kinds.items())),
            "порядок строк -- порядок, в котором объявления видит движок: файлы отсортированы, "
            "внутри файла сверху вниз; ordinal == номер объекта в реестре",
            "dup -- 1, если это имя объявлено в кампании больше одного раза (таких строк 8)",
            f"регистр: {len(mixed)} имён несут заглавные ({', '.join(mixed[:3])}, ...), вопреки "
            "R7 §2.7; но ни одно имя не написано в кампании двумя способами, поэтому "
            "регистронезависимый порт и регистрозависимая таблица sub_5CAB90 тут не расходятся",
        ],
        ("ordinal", "name", "kind", "file", "line", "dup"),
        [
            (
                str(ordinal),
                name,
                kind,
                file,
                str(line),
                "1" if seen[name.lower()] > 1 else "0",
            )
            for ordinal, (name, kind, file, line) in enumerate(decls)
        ],
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
