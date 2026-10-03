#!/usr/bin/env python3
"""Этап 1 чистки комментариев: механически убрать из комментариев `crates/**/*.rs`
ссылки на задачи, вехи, волны, раунды, звёздочки и указатели на удалённые доки.

Правится ТОЛЬКО текст комментариев (`//`, `///`, `//!`, хвостовые `// ...`).
Код, строки, блочные комментарии, ограждённые ``` блоки и строки с отступом >= 4
пробелов после маркера (код в доках) не трогаются.

Что делается:
  * токены: KDR-N, M\\d+.\\d+, T\\d+.\\d+, TD-X.., B\\d.\\d, «сессия X», «раунд N»,
    «волна N/X», «Этап N», звёздочка-маркер; дата ГГГГ-ММ-ДД -- только как
    единственное содержимое скобок или префикс-ярлык «ДАТА:»;
  * токен вырезается только в «тегоподобных» позициях: скобки целиком из тегов,
    начало строки, `ТЕГ:` , `, ТЕГ` в конце/перед `)`/`,`; голое упоминание
    посреди фразы («по KDR-131 здесь...») НЕ трогается -- это правка по смыслу;
  * указатели `(см. docs/audit/...)`, `(KNOWN_DIVERGENCES)`, `PLAN.md` в скобках
    или хвостовой фразой `Recon: docs/audit/...`;
  * остатки: пустые скобки, висячие запятые, двойные пробелы; изменённая строка
    короче 12 букв/цифр удаляется; строки-разделители `// ------` удаляются;
    пустые `//`-строки схлопываются до одной и не стоят в начале/конце блока.

Инварианты (assert на каждый непрерывный блок комментариев): мультимножество
`sub_XXXXXX`, `0xXXXXXX` и меток ДИЗ/ПСК/ДАН/ВЫВ не меняется.
Строки с адресами/метками не удаляются никогда.

Запуск:  python3 tools/refactor/strip_task_refs.py [--dry-run] [--sample 60] [пути...]
"""
import argparse
import bisect
import collections
import json
import os
import random
import re
import sys

# ---------------------------------------------------------------- лексер Rust
_TOK = re.compile(r"//[^\n]*|/\*|(?<![\w])(?:br|r)(#*)\"|\"|'")
_STR = re.compile(r'(?:[^"\\]|\\.)*"', re.S)
_CHR = re.compile(r"'(?:\\(?:x[0-9a-fA-F]{2}|u\{[0-9a-fA-F_]+\}|[^\n])|[^\\'\n])'")
_BLK = re.compile(r"/\*|\*/")


def line_comments(text):
    """Абсолютные смещения начала `//`-комментариев (до конца строки)."""
    out = []
    pos = 0
    n = len(text)
    while pos < n:
        m = _TOK.search(text, pos)
        if not m:
            break
        s = m.group(0)
        if s.startswith("//"):
            out.append((m.start(), m.end()))
            pos = m.end()
        elif s == "/*":
            depth = 1
            pos = m.end()
            while depth and pos < n:
                b = _BLK.search(text, pos)
                if not b:
                    pos = n
                    break
                depth += 1 if b.group(0) == "/*" else -1
                pos = b.end()
        elif s == '"':
            e = _STR.match(text, m.end())
            pos = e.end() if e else n
        elif s == "'":
            e = _CHR.match(text, m.start())
            pos = e.end() if e else m.start() + 1
        else:  # raw string
            close = '"' + m.group(1)
            i = text.find(close, m.end())
            pos = n if i < 0 else i + len(close)
    return out


def strip_comments(text):
    """Код без `//`-комментариев, без хвостовых пробелов и пустых строк."""
    parts = []
    last = 0
    for a, b in line_comments(text):
        parts.append(text[last:a])
        last = b
    parts.append(text[last:])
    code = "".join(parts)
    return "\n".join(l.rstrip() for l in code.split("\n") if l.strip())


# ------------------------------------------------------------------- токены
KDR = r"KDR-\d+(?:\s*/\s*(?:KDR-)?\d+|\s*,\s*KDR-\d+)*(?![\w-])(?!/\d)"
MIL = r"\b[MT]\d+\.\d+(?:\.\d+)*(?:\s*[–-]\s*[MT]?\d+(?:\.\d+)+)?"
TD = r"\bTD-[A-Z]\w*"
BT = r"\bB\d\.\d\b"
SESS = r"[Сс]ессии?\s+[A-ZА-Я]\b(?:\s*[,/и]\s*[A-ZА-Я]\b)*"
RND = r"[Рр]аунд[а-я]*\s+\d+"
WAVE = (r"[Вв]олн[аыуе]\s+(?:\d+(?:-хвост)?(?![\wА-Яа-я])|"
        r"[A-ZА-Я]\d?(?:\.\d+)?(?![\wА-Яа-я]))")
ETAP = r"[Ээ]тап\s+\d+"
DATE = r"(?<![\w/.-])20\d\d-\d\d-\d\d(?![\w/-]|\.\w)"
WEAK = r"(?<![\w.])[A-Z]\d{1,2}[a-z]?(?:\.\d+)?(?![\w-])"
STRONG = "(?:%s)" % "|".join([KDR, MIL, TD, BT, SESS, RND, WAVE, ETAP])
TOK = "(?:%s|%s|%s)" % (STRONG, DATE, WEAK)
SEP = r"(?:\s*[,;/+&]\s*|\s+)"
G = r"(?<![\w/.-])%s(?:%s%s)*" % (TOK, SEP, TOK)
G_RE = re.compile(G)
STRONG_RE = re.compile(STRONG)
DATE_ONLY_RE = re.compile(r"^(?:%s|[\s,;/+&])+$" % DATE)

STAR = re.compile(r"⭐+\s*")

# указатели на несуществующие доки
REFPATH = (r"`?(?:[\w.-]+/)*(?:docs/audit/[\w./-]*\w|[\w./-]*KNOWN_DIVERGENCES(?:\.md)?|PLAN\.md)`?"
           r"(?:\s*§+\s*[\w.]+(?:\s*,\s*§?\s*[\w.]+)*(?:\s*,\s*(?:step|шаг|item)\s*\d+)?)?")
LABEL = r"(?:см\.?|see|cf\.?|recon(?:naissance)?|разведка|разбор|источник|details?)"
# хвост указателя: § разделов и номера TD-xxx (аудит-ярлыки)
REFTAIL = (r"(?:\s*(?:,|;|и|and)?\s*(?:TD-[A-Za-z0-9]+(?:/TD-[A-Za-z0-9]+)*"
           r"|§+\s*[\w.]+(?:\s*,\s*§?\s*[\w.]+)*(?:\s*,\s*(?:step|шаг|item)\s*\d+)?))*")
REFX = REFPATH + REFTAIL
REFS = r"(?:%s\s*[:—-]?\s*)?%s(?:\s*(?:,|;|and|и)\s*(?:%s\s*[:—-]?\s*)?%s)*" % (LABEL, REFX, LABEL, REFX)
REF_PAREN = re.compile(r"\s*\(\s*%s\s*\)" % REFS, re.I)
LBL2 = (r"(?:Recon|Разведка|Разбор(?: оригинала)?|Источник|См\.|см\.|See|see|Details|"
        r"Контракты?(?: с адресами)?|Аудит)")
# фраза-указатель в конце строки: «... Аудит: docs/audit/x.md §8 TD-Q06.»
REF_TAIL = re.compile(r"\s*%s\s*[:—-]\s*%s(?=\s*[.;,]?\s*$)" % (LBL2, REFX))
# строка целиком из указателя (с ярлыком или без)
REF_LINE = re.compile(r"^(?:%s\s*[:—-]\s*)?%s\s*[.;:]?\s*(?:проба-источник:?)?\s*$" % (LBL2, REFX))
# ярлык-указатель в начале строки, дальше самостоятельное предложение
REF_LEAD = re.compile(r"^%s\s*[:—-]\s*%s\s*[.;:]\s+(?=\S)" % (LBL2, REFX))

ADDR = re.compile(r"\bsub_[0-9A-Fa-f]{6}\b|\b0x[0-9A-Fa-f]{6}\b|ДИЗ|ПСК|ДАН|ВЫВ")
FENCE = re.compile(r"^\s*```")
LINE = re.compile(r"^(\s*)(//!|///(?!/)|//(?![/!]))(.*)$", re.S)
DECOR = re.compile(r"^[-=_#*~+/\\ ]{4,}$")


def in_code_span(text, pos):
    return text.count("`", 0, pos) % 2 == 1


def rsub(rx, repl, text, valid=None):
    """re.sub, но совпадения внутри `...` и невалидные группы пропускаются."""
    out = []
    last = 0
    for m in rx.finditer(text):
        if in_code_span(text, m.start()) or (valid and not valid(m)):
            continue
        out.append(text[last:m.start()])
        out.append(repl(m) if callable(repl) else m.expand(repl))
        last = m.end()
    if not out:
        return text
    out.append(text[last:])
    return "".join(out)


def _valid_g(m, g=0, date_ok=False):
    s = m.group(g)
    if STRONG_RE.search(s):
        return True
    return date_ok and bool(DATE_ONLY_RE.match(s))


def _compile_rules():
    R = []
    # (имя, regex, замена, проверка группы)
    # C1: скобки целиком из тегов (допустима одна дата)
    R.append(("c1", re.compile(r"\s*[(\[]\s*(%s)\s*[)\]]" % G),
              "", lambda m: _valid_g(m, 1, True)))
    # жирный тег: **ТЕГ.** / **ТЕГ:**
    R.append(("bold", re.compile(r"\*\*\s*(%s)\s*[:.,]?\s*\*\*\s*" % G),
              "", lambda m: _valid_g(m, 1)))
    # С2: тег в начале скобки: (ТЕГ: ...
    R.append(("c2", re.compile(r"([(\[])\s*(%s)\s*(?:[:,;]|\s—|\s--)\s*" % G),
              r"\1", lambda m: _valid_g(m, 2)))
    # С3: тег в начале строки
    R.append(("c3", re.compile(r"^((?:\*\*|⛔\s*|⚠️?\s*)*)(%s)\s*(?:[:;,.]|—|--|–)?\s*" % G),
              r"\1", lambda m: _valid_g(m, 2)))
    # дата-ярлык в начале строки: ДАТА:
    R.append(("c3d", re.compile(r"^((?:\*\*|⛔\s*|⚠️?\s*)*)(%s)\s*:\s*" % G),
              r"\1", lambda m: _valid_g(m, 2, True)))
    # С6: ТЕГ: где угодно (кроме чисто дат)
    R.append(("c6", re.compile(r"(%s)\s*:\s*" % G), "", lambda m: _valid_g(m, 1)))
    # С4: хвост строки: ", ТЕГ" / " — ТЕГ"
    R.append(("c4", re.compile(r"\s*(?:[,;:]|—|–|--|-)\s*(%s)(?=[\s.)\]]*$)" % G),
              "", lambda m: _valid_g(m, 1)))
    # С5: ", ТЕГ" перед запятой/скобкой
    R.append(("c5", re.compile(r"\s*[,;]\s*(%s)(?=\s*[,;)\]])" % G),
              "", lambda m: _valid_g(m, 1)))
    R.append(("ref_paren", REF_PAREN, "", None))
    R.append(("ref_tail", REF_TAIL, "", None))
    R.append(("ref_line", REF_LINE, "", None))
    R.append(("ref_lead", REF_LEAD, "", None))
    return R


RULES = _compile_rules()

CLEAN = [
    (re.compile(r"\s*\(\s*\)"), ""),
    (re.compile(r"\s*\[\s*\]"), ""),
    (re.compile(r"(?<=\()\s*[,;:]\s*"), ""),
    (re.compile(r"\s*[,;]\s*(?=\))"), ""),
    (re.compile(r",(\s*,)+"), ","),
    (re.compile(r"\s+(?=[,.;])"), ""),
    (re.compile(r"\*\*\s*\*\*"), ""),
]


def transform_body(body, at_start=True):
    """Возвращает (новое тело, флаг заглавной буквы). Тело без маркера и ведущего пробела."""
    cap = False
    new = body
    for _ in range(6):
        prev = new
        new = rsub(STAR, "", new)
        for name, rx, repl, valid in RULES:
            if name == "c3" and not at_start:
                continue  # строка -- продолжение фразы: префикс не снимаем
            before = new
            new = rsub(rx, repl, new, valid)
            if new != before and name in ("c3", "c3d", "bold"):
                cap = True
        if new == prev:
            break
    if new == body:
        return body, False
    for rx, repl in CLEAN:
        new = rsub(rx, repl, new)
    if not body.lstrip().startswith("|"):
        new = re.sub(r"(?<=\S)  +(?=\S)", " ", new)
    new = new.strip()
    new = re.sub(r"^(?:[:,;.\-—–+&/]+\s+)+", "", new)
    # висячее « —»/« --» в конце, если его не было до правки
    if not re.search(r"(—|--)\s*$", body):
        new = re.sub(r"\s+(—|--)\s*$", "", new)
    if cap:
        m = re.match(r"^((?:\*\*|⛔|⚠️?|\s)*)([a-zа-яё])", new)
        # идентификаторы (play_stream_once, foo::bar, foo(...)) не капитализируем
        if m and not re.match(r"^(?:\*\*|⛔|⚠️?|\s)*\S*[_():./<>=\[\]-]", new):
            new = m.group(1) + m.group(2).upper() + new[m.end():]
    return new, cap


def meaningful(s):
    return sum(1 for c in s if c.isalnum())


LABEL_ONLY = re.compile(
    r"^\W*(?:recon|разведка|разбор|источник|см|see|details?|контракты|аудит)?\W*$", re.I)


def is_empty_after_strip(nb):
    """Остаток после вырезания тегов не несёт текста: пусто, пунктуация, голый ярлык.
    Короткие, но живые хвосты фразы («События.», «It opens with») сохраняем:
    удаление оборвёт предложение, перенесённое с предыдущей/на следующую строку."""
    return meaningful(nb) < 3 or bool(LABEL_ONLY.match(nb))


def addr_counter(texts):
    c = collections.Counter()
    for t in texts:
        c.update(ADDR.findall(t))
    return c


# ----------------------------------------------------------- обработка файла
class Stats:
    def __init__(self):
        self.changed = 0        # изменённых строк (не удалённых)
        self.dropped = 0        # удалённых строк-комментариев (целых)
        self.trailing_dropped = 0
        self.blank_removed = 0
        self.decor_removed = 0
        self.comment_before = 0
        self.comment_after = 0
        self.samples = []


def new_line(indent, marker, lead, body):
    if not body:
        return indent + marker
    return indent + marker + (lead if lead else " ") + body


def process_text(text, st, path):
    lines = text.split("\n")
    starts = [0]
    for l in lines[:-1]:
        starts.append(starts[-1] + len(l) + 1)
    cmts = {}
    for a, b in line_comments(text):
        li = bisect.bisect_right(starts, a) - 1
        cmts[li] = a - starts[li]
    out = list(lines)
    drop = set()

    # --- хвостовые комментарии
    for li, col in cmts.items():
        line = lines[li]
        code = line[:col]
        if not code.strip():
            continue
        com = line[col:]
        m = LINE.match(com)
        if not m:
            continue
        marker = m.group(2)
        rest = m.group(3)
        body = rest.strip()
        if not body:
            continue
        newb, _ = transform_body(body)
        if newb == body:
            continue
        assert addr_counter([body]) == addr_counter([newb]), (path, li + 1, body, newb)
        if is_empty_after_strip(newb) and not ADDR.search(newb):
            out[li] = code.rstrip()
            st.trailing_dropped += 1
            st.samples.append((path, li + 1, line.strip(), "<хвост удалён>"))
        else:
            out[li] = code + marker + " " + newb
            st.changed += 1
            st.samples.append((path, li + 1, line.strip(), out[li].strip()))

    # --- блоки строк-комментариев
    only = {}
    for li, col in cmts.items():
        if lines[li][:col].strip():
            continue
        m = LINE.match(lines[li])
        if m:
            only[li] = m
    st.comment_before += len(only)
    idxs = sorted(only)
    i = 0
    while i < len(idxs):
        j = i
        while (j + 1 < len(idxs) and idxs[j + 1] == idxs[j] + 1
               and only[idxs[j + 1]].group(2) == only[idxs[i]].group(2)):
            j += 1
        run = idxs[i:j + 1]
        i = j + 1
        _process_run(lines, only, run, out, drop, st, path)
    res = [l for k, l in enumerate(out) if k not in drop]
    st.comment_after += len(only) - len(drop)
    return "\n".join(res)


def _process_run(lines, only, run, out, drop, st, path):
    kind = only[run[0]].group(2)
    ents = []  # [li, indent, lead, body, protected, newbody|None(drop)]
    fence = False
    for li in run:
        m = only[li]
        indent, rest = m.group(1), m.group(3)
        lead = rest[:len(rest) - len(rest.lstrip(" "))]
        body = rest.strip()
        prot = False
        if FENCE.match(rest):
            fence = not fence
            prot = True
        elif fence or len(lead) >= 5:
            prot = True
        ents.append([li, indent, lead, body, prot, body])
    orig_bodies = [e[3] for e in ents]
    # построчно
    for k, e in enumerate(ents):
        li, indent, lead, body, prot, _ = e
        if prot or not body:
            continue
        if ADDR.search(body):
            nb, _c = transform_body(body)
            e[5] = nb
            continue
        if DECOR.match(body) and (kind == "//" or k == 0 or not ents[k - 1][3]):
            e[5] = None
            st.decor_removed += 1
            continue
        starts = k == 0 or not ents[k - 1][3] or ents[k - 1][3].rstrip().endswith(
            (".", "!", "?", ":", ";", "»", ")", "*", "`"))
        nb, _c = transform_body(body, starts)
        if nb != body and is_empty_after_strip(nb):
            e[5] = None
        else:
            e[5] = nb
    # пустые строки: схлопнуть, убрать по краям
    keep = []
    for e in ents:
        if e[5] is None:
            continue
        keep.append(e)
    final = []
    for e in keep:
        blank = (not e[5].strip()) and not e[4]
        if blank and (not final or (not final[-1][5].strip() and not final[-1][4])):
            continue
        final.append(e)
    while final and not final[-1][5].strip() and not final[-1][4]:
        final.pop()
    # инвариант адресов по блоку
    new_bodies = [e[5] for e in final]
    assert addr_counter(orig_bodies) == addr_counter(new_bodies), (
        path, run[0] + 1, addr_counter(orig_bodies) - addr_counter(new_bodies))
    kept_li = {e[0] for e in final}
    for e in ents:
        li = e[0]
        if li not in kept_li:
            drop.add(li)
            if e[3]:
                st.dropped += 1
                st.samples.append((path, li + 1, e[3], "<строка удалена>"))
            else:
                st.blank_removed += 1
        elif e[5] != e[3]:
            out[li] = new_line(e[1], kind, e[2], e[5])
            st.changed += 1
            st.samples.append((path, li + 1, e[3], e[5]))
    # непустые доки: пустые первая/последняя строки уже убраны; блок без строк допустим


def iter_files(paths):
    for root in paths:
        if os.path.isfile(root):
            yield root
            continue
        for dp, dn, fn in os.walk(root):
            dn[:] = sorted(d for d in dn if d not in ("target", ".git"))
            for f in sorted(fn):
                if f.endswith(".rs"):
                    yield os.path.join(dp, f)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("paths", nargs="*", default=["crates"])
    ap.add_argument("--dry-run", action="store_true")
    ap.add_argument("--sample", type=int, default=60)
    ap.add_argument("--seed", type=int, default=1)
    ap.add_argument("--grep", help="показывать только примеры, где «до» подходит под regex")
    ap.add_argument("--stats", help="json-файл со статистикой по файлам")
    a = ap.parse_args()
    total = Stats()
    per_file = {}
    for p in iter_files(a.paths):
        with open(p, encoding="utf-8", newline="") as f:
            text = f.read()
        st = Stats()
        new = process_text(text, st, p)
        # файловый инвариант
        assert addr_counter([text]) == addr_counter([new]), p
        assert strip_comments(text) == strip_comments(new), p
        if new != text:
            per_file[p] = (st.changed, st.dropped + st.trailing_dropped + st.blank_removed)
            if not a.dry_run:
                with open(p, "w", encoding="utf-8", newline="") as f:
                    f.write(new)
        for k in ("changed", "dropped", "trailing_dropped", "blank_removed",
                  "decor_removed", "comment_before", "comment_after"):
            setattr(total, k, getattr(total, k) + getattr(st, k))
        total.samples.extend(st.samples)
    print("изменено строк: %d; удалено строк-комментариев: %d (в т.ч. пустых %d, из непустых -- разделителей %d); "
          "хвостовых комментариев снято: %d" % (
              total.changed, total.dropped + total.blank_removed,
              total.blank_removed, total.decor_removed, total.trailing_dropped))
    print("строк-комментариев (целиком комментарий): до %d, после %d" % (
        total.comment_before, total.comment_after))
    if a.stats:
        with open(a.stats, "w") as f:
            json.dump(per_file, f, indent=0)
    random.seed(a.seed)
    smp = [x for x in total.samples if not a.grep or re.search(a.grep, x[2] + "\n" + x[3])]
    for p, ln, b, n in random.sample(smp, min(a.sample, len(smp))):
        print("%s:%d\n  - %s\n  + %s" % (p, ln, b[:200], n[:200]))


if __name__ == "__main__":
    main()
