#!/usr/bin/env python3
"""Снять золотые таблицы лексики языка `.act` (ANTLR 2.7) ДАННЫМИ из `kdgame.exe`.

⚠️ **Это НЕ исполнение байтов оригинала**, в отличие от `gen_gold_cursor.py` и
`gen_gold_m7.py`. Причина названа прямо: чтобы «исполнить» `ActScriptLexer::initLiterals`,
пришлось бы поднять в эмуляторе весь рантайм ANTLR 2.7 — `_STL::map<string,int>`,
`ANTLR_USE_NAMESPACE(std)string`, `operator new` и SEH-кадр функции. Обе таблицы при этом
лежат в образе КАК ДАННЫЕ и читаются без единого исполненного такта:

* **`off_7097F8`** — таблица указателей `ActScriptParser::getTokenNames()`, 264 записи,
  индекс = номер токена, значение = указатель на C-строку. Дубль для древесного парсера —
  **`off_709148`** (`ActTreeParser`), генератор читает ОБЕ и требует их совпадения.
  Число 264 держится ещё и тем, что запись 264 в обеих таблицах — нулевой указатель.
* **`sub_5F9910`** = `ActScriptLexer::initLiterals`, 7998 байт: 103 повторения плиты
  `push <VA строки>` … `call sub_5F9610` (`map::operator[]`) … `mov dword ptr [eax], <id>`.
  Строка и номер токена берутся прямо из операндов этих инструкций.

Разбор — `docs/audit/recon-script-01-grammar.md` §2.1, спека — §1/§5
`docs/superpowers/specs/2026-08-16-script-engine.md`.

Ценность та же, что у любого голдена проекта: числа посчитаны НЕ портом, и лексер обязан
совпасть с ними буква-в-букву. Таблица стережёт ровно то, на чём лексер ломается молча —
пропущенное или лишнее ключевое слово, съехавшая нумерация типов узлов AST.

    python3 tools/gen_gold_act_tokens.py [--exe PATH]

Выход — TSV в `crates/kdgame/oracle/gold/`:

* `act_tokens.tsv`   — 264 строки `номер → имя токена`;
* `act_keywords.tsv` — 103 строки `ключевое слово → номер токена`.
"""

from __future__ import annotations

import argparse
import datetime
import struct
import sys
from pathlib import Path

import capstone
import pefile

sys.path.insert(0, str(Path(__file__).resolve().parent))
from kdr_env import RECON_DIR, env_dir  # noqa: E402
GOLD = Path(__file__).resolve().parent.parent / "crates/kdgame/oracle/gold"

# VA источников. Все три — из `docs/audit/recon-script-01-grammar.md` §2.1.
TOKEN_NAMES_VA = 0x7097F8  # ActScriptParser::getTokenNames
TREE_NAMES_VA = 0x709148  # ActTreeParser::getTokenNames (дубль)
NUM_TOKENS = 264  # ActScriptParser::getNumTokens (sub_5E2B80)
INIT_LITERALS_VA = 0x5F9910  # ActScriptLexer::initLiterals
INIT_LITERALS_LEN = 7998
MAP_SUBSCRIPT_VA = 0x5F9610  # _STL::map<string,int>::operator[]
EXPECTED_LITERALS = 103

# Якоря самопроверки. Они снимались ЧЕЛОВЕКОМ отдельно (спека §1) — если разбор образа с ними
# разойдётся, значит сломан разбор, и генератор обязан упасть, а не подогнать таблицу.
ANCHOR_NAMES = {
    4: "ACT_DEFINE",
    8: "WALK_ACT",
    17: "WAIT_ACT",
    19: "SSCENE_ACT",
    80: "EQUAL_COND",
    94: "TRIGGER_DEFINE",
    95: "STRIGGER_DEFINE",
    153: "PARALLEL",
    154: "SEQUENTIAL",
    # Шесть сообщений `qsend`. Кавычки — ЧАСТЬ строки в таблице имён: так ANTLR помечает имя
    # токена, у которого есть литерал.
    239: '"quest_task_completed"',
    240: '"quest_task_failed"',
    241: '"quest_start_task_completed"',
    242: '"quest_start_task_failed"',
    243: '"quest_end_task_completed"',
    244: '"quest_end_task_failed"',
}


class Image:
    """Плоское чтение PE по VA. Ровно то же отображение, что у `tools/pe_disasm.py`."""

    def __init__(self, path: Path) -> None:
        self.pe = pefile.PE(str(path), fast_load=True)
        self.base = self.pe.OPTIONAL_HEADER.ImageBase
        self.data = bytes(self.pe.__data__)

    def offset(self, va: int) -> int | None:
        for sec in self.pe.sections:
            sec_va = self.base + sec.VirtualAddress
            span = max(sec.Misc_VirtualSize, sec.SizeOfRawData)
            if sec_va <= va < sec_va + span:
                raw = sec.PointerToRawData + (va - sec_va)
                # За `SizeOfRawData` начинается .bss: в файле этих байт нет вовсе.
                if raw < sec.PointerToRawData + sec.SizeOfRawData:
                    return raw
                return None
        return None

    def u32(self, va: int) -> int:
        off = self.offset(va)
        if off is None:
            raise ValueError(f"VA {va:#x} не отображён ни одной секцией")
        return struct.unpack_from("<I", self.data, off)[0]

    def cstring(self, va: int) -> str | None:
        """C-строка по VA. Возвращает `None`, если VA не в файле."""
        off = self.offset(va)
        if off is None:
            return None
        end = self.data.index(b"\0", off)
        # Имена токенов ANTLR — ASCII; cp1251 стоит здесь только затем, чтобы байт >127
        # не уронил генератор молча, а доехал до самопроверки.
        return self.data[off:end].decode("cp1251")

    def code(self, va: int, length: int) -> bytes:
        off = self.offset(va)
        if off is None:
            raise ValueError(f"VA {va:#x} не отображён ни одной секцией")
        return self.data[off : off + length]


def read_token_names(img: Image, table_va: int) -> list[tuple[int, str]]:
    """264 пары `(VA имени, имя)` из указательной таблицы."""
    out: list[tuple[int, str]] = []
    for i in range(NUM_TOKENS):
        ptr = img.u32(table_va + 4 * i)
        if ptr == 0:
            raise SystemExit(
                f"таблица {table_va:#x}: запись {i} — нулевой указатель, "
                f"а непустых имён ожидалось {NUM_TOKENS}"
            )
        name = img.cstring(ptr)
        if name is None:
            raise SystemExit(f"таблица {table_va:#x}: запись {i} указывает вне файла")
        out.append((ptr, name))
    return out


def read_literals(img: Image) -> list[tuple[int, int, str, int]]:
    """Пары «литерал → номер токена» из `sub_5F9910`.

    Возвращает `(VA инструкции с номером, VA строки, строка, номер токена)` в порядке
    вставки — то есть в том, в каком их кладёт сама функция.

    Плита, повторяющаяся 103 раза (первая — по `0x5F9949`):

        push 0x699600                 ; VA литерала
        ...                           ; ctor _STL::string
        call 0x5F9610                 ; map<string,int>::operator[] -> eax
        mov  dword ptr [eax], 0xC6    ; номер токена

    Пара засчитывается ТОЛЬКО если между `push` и `mov` последним вызовом был
    `call sub_5F9610`. Без этого условия в пары попал бы любой `push` адреса, который
    случайно указывает на печатаемые байты, — например `push 0x672CFE` в SEH-прологе.
    """
    code = img.code(INIT_LITERALS_VA, INIT_LITERALS_LEN)
    md = capstone.Cs(capstone.CS_ARCH_X86, capstone.CS_MODE_32)

    pairs: list[tuple[int, int, str, int]] = []
    pending: tuple[int, str] | None = None
    last_call: int | None = None
    covered = INIT_LITERALS_VA
    for ins in md.disasm(code, INIT_LITERALS_VA):
        covered = ins.address + ins.size
        if ins.mnemonic == "push" and ins.op_str.startswith("0x"):
            va = int(ins.op_str, 16)
            text = img.cstring(va)
            if text and len(text) < 64 and all(32 <= ord(c) < 127 for c in text):
                pending = (va, text)
        elif ins.mnemonic == "call" and ins.op_str.startswith("0x"):
            last_call = int(ins.op_str, 16)
        elif ins.mnemonic == "mov" and ins.op_str.startswith("dword ptr [eax], 0x"):
            token = int(ins.op_str.rsplit(", ", 1)[1], 16)
            if last_call == MAP_SUBSCRIPT_VA and pending is not None:
                pairs.append((ins.address, pending[0], pending[1], token))
            pending = None
            last_call = None

    end = INIT_LITERALS_VA + INIT_LITERALS_LEN
    if covered != end:
        raise SystemExit(
            f"дизассемблер встал на {covered:#x}, не дойдя до {end:#x}: "
            "линейный разбор разъехался, парам верить нельзя"
        )
    return pairs


def selfcheck(names: list[tuple[int, str]], pairs: list[tuple[int, int, str, int]]) -> None:
    """Всё, что расходится с замером человека, — падение, а не правка числа."""
    for token, expected in ANCHOR_NAMES.items():
        got = names[token][1]
        if got != expected:
            raise SystemExit(f"якорь {token}: ожидалось {expected!r}, в образе {got!r}")

    if len(pairs) != EXPECTED_LITERALS:
        raise SystemExit(
            f"в sub_5F9910 найдено {len(pairs)} пар, а разведка обещала {EXPECTED_LITERALS}. "
            "Это НАХОДКА: разобраться, а не подгонять."
        )

    tokens = [t for _, _, _, t in pairs]
    if len(set(tokens)) != len(tokens):
        raise SystemExit("один номер токена получил два литерала")
    lits = [s for _, _, s, _ in pairs]
    if len(set(lits)) != len(lits):
        raise SystemExit("один литерал вставлен дважды")

    # Главное утверждение отчёта разведки: литерал буква-в-букву равен имени токена,
    # взятому в кавычки, и множество литералов ТОЧНО совпадает с множеством «кавычных» имён.
    for _, _, lit, token in pairs:
        if names[token][1] != f'"{lit}"':
            raise SystemExit(
                f"литерал {lit!r} стоит на токене {token}, чьё имя {names[token][1]!r} — "
                "то есть алиас всё-таки есть"
            )
    quoted = {i for i, (_, n) in enumerate(names) if n.startswith('"') and n.endswith('"')}
    if quoted != set(tokens):
        only_names = sorted(quoted - set(tokens))
        only_init = sorted(set(tokens) - quoted)
        raise SystemExit(
            f"«кавычных» имён {len(quoted)}, литералов {len(tokens)}; "
            f"только в таблице имён: {only_names}, только в initLiterals: {only_init}"
        )


def write(name: str, provenance: list[str], header: tuple[str, ...], rows: list[tuple[str, ...]]) -> None:
    GOLD.mkdir(parents=True, exist_ok=True)
    path = GOLD / name
    with path.open("w", encoding="utf-8", newline="\n") as fh:
        for line in provenance:
            fh.write(f"# {line}\n")
        fh.write("\t".join(header) + "\n")
        for row in rows:
            fh.write("\t".join(row) + "\n")
    print(f"crates/kdgame/oracle/gold/{name}: {len(rows)} строк")


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--exe", type=Path, default=None)
    ap.add_argument(
        "--date",
        default="2026-08-16",
        help="дата снятия в шапке TSV (по умолчанию — день, когда таблицы заведены)",
    )
    args = ap.parse_args()
    if args.exe is None:
        args.exe = env_dir(RECON_DIR) / "kdgame/bin/kdgame.exe"
    if not args.exe.is_file():
        print(f"нет бинарника: {args.exe}", file=sys.stderr)
        return 2
    # Дата в шапке — константа, а не `today()`: иначе каждый прогон менял бы файлы и
    # генератор перестал бы быть идемпотентным.
    datetime.date.fromisoformat(args.date)

    img = Image(args.exe)
    names = read_token_names(img, TOKEN_NAMES_VA)
    tree_names = read_token_names(img, TREE_NAMES_VA)
    if [n for _, n in names] != [n for _, n in tree_names]:
        raise SystemExit(
            f"таблицы {TOKEN_NAMES_VA:#x} и {TREE_NAMES_VA:#x} разошлись — "
            "древесный парсер видит другую нумерацию"
        )
    # Запись 264 обязана быть нулевой в ОБЕИХ таблицах: это и есть доказательство,
    # что токенов ровно 264, а не «мы столько насчитали».
    for table_va in (TOKEN_NAMES_VA, TREE_NAMES_VA):
        if img.u32(table_va + 4 * NUM_TOKENS) != 0:
            raise SystemExit(f"таблица {table_va:#x} длиннее {NUM_TOKENS} записей")

    pairs = read_literals(img)
    selfcheck(names, pairs)

    common = [
        "снято ДАННЫМИ из PE по алгоритму, снятому дизассемблером, "
        "а НЕ исполнением байтов -- tools/gen_gold_act_tokens.py",
        f"источник: kdgame.exe (1.64), дата снятия {args.date}; "
        "разбор -- docs/audit/recon-script-01-grammar.md §2.1",
    ]

    write(
        "act_tokens.tsv",
        common
        + [
            f"VA таблицы имён: {TOKEN_NAMES_VA:#x} (ActScriptParser::getTokenNames), "
            f"дубль {TREE_NAMES_VA:#x} (ActTreeParser) -- прочитаны обе, совпали",
            f"записей {NUM_TOKENS}; запись {NUM_TOKENS} в обеих таблицах -- нулевой указатель",
            "имя в кавычках == у токена есть литерал (см. act_keywords.tsv); "
            "колонка literal -- то же имя без кавычек, `-` если литерала нет",
        ],
        ("token", "name", "literal", "name_va"),
        [
            (
                str(i),
                name,
                name[1:-1] if name.startswith('"') and name.endswith('"') else "-",
                f"{va:#x}",
            )
            for i, (va, name) in enumerate(names)
        ],
    )

    write(
        "act_keywords.tsv",
        common
        + [
            f"источник пар: {INIT_LITERALS_VA:#x} = ActScriptLexer::initLiterals "
            f"({INIT_LITERALS_LEN} байт), плита `push <строка>` .. "
            f"`call {MAP_SUBSCRIPT_VA:#x}` (map::operator[]) .. `mov [eax], <номер>`",
            f"пар {EXPECTED_LITERALS}; каждая сверена с именем токена из {TOKEN_NAMES_VA:#x}: "
            "литерал == имя без кавычек, алиасов нет",
            "init_va -- адрес инструкции, кладущей номер; по нему же восстанавливается "
            "порядок вставки (он НЕ по номеру токена)",
        ],
        ("token", "keyword", "token_name", "string_va", "init_va"),
        [
            (str(token), lit, names[token][1], f"{str_va:#x}", f"{ins_va:#x}")
            for ins_va, str_va, lit, token in sorted(pairs, key=lambda p: p[3])
        ],
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
