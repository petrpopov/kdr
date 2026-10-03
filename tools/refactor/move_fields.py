#!/usr/bin/env python3
"""Этап 6, фаза A: вынос полей GameScene в подструктуру (только перенос данных).

Запуск (из корня репозитория):
  python3 tools/refactor/move_fields.py --group JournalUi --var journal \
      --file journal_ui --doc "Дневник: ..." \
      --fields journal_theme=theme,journal_entry=entry,...
  python3 tools/refactor/move_fields.py --delete grid_diagnostic,object_draws

Что делает:
  1. вырезает блоки полей (доккомментарии + строка поля) из `pub struct GameScene` (mod.rs);
  2. пишет `state/<file>.rs` со структурой `pub(in crate::level::scene) struct <Group>`;
  3. в литерале `let mut scene = Self { .. }` (load/constructors.rs) собирает записи этих полей
     в один блок `var: Group { .. }` в позиции первой записи, сохраняя ПОРЯДОК записей;
  4. переписывает обращения `(self|scene|s|..).old` (без вызова метода) в `.var.new` по level/scene/**
     и doc-ссылки [`Self::old`] / [`GameScene::old`] -> [`Group::new`];
  5. печатает остатки.
Режим `--fix-from cargo.json` правит по диагностикам компилятора (E0609/E0610): лишние
переписывания откатывает, пропущенные (`no field old on GameScene`) дописывает.
"""
import argparse
import json
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
SCENE = ROOT / "crates/kdgame/src/level/scene"
MOD = SCENE / "mod.rs"
CTOR = SCENE / "load/constructors.rs"
STATE = SCENE / "state"
RECEIVERS = ["self", "scene", "s", "game", "again", "arrived", "china", "first", "second", "row", "virgin"]


def parse_struct(lines):
    start = next(i for i, l in enumerate(lines) if l.startswith("pub struct GameScene {"))
    end = next(i for i in range(start, len(lines)) if lines[i] == "}")
    blocks = []  # (name, first_line, last_line)
    i = start + 1
    first = i
    while i < end:
        m = re.match(r"^    ([a-z_0-9]+): .*,$", lines[i])
        if m:
            blocks.append((m.group(1), first, i))
            first = i + 1
        elif not re.match(r"^    (//|#\[)", lines[i]) and lines[i].strip():
            sys.exit("неожиданная строка в struct: %d: %s" % (i + 1, lines[i]))
        i += 1
    return start, end, blocks


def parse_ctor(lines):
    start = next(i for i, l in enumerate(lines) if l.strip() == "let mut scene = Self {")
    end = next(i for i in range(start, len(lines)) if lines[i] == "        };")
    starts = [i for i in range(start + 1, end) if re.match(r"^ {12}([a-z_0-9]+)(:| ?,)", lines[i])]
    entries = []
    for k, s in enumerate(starts):
        # префикс: комментарии/пустые строки на отступе 12 непосредственно перед записью
        p = s
        lo = starts[k - 1] if k else start
        while p - 1 > lo and (re.match(r"^ {12}//", lines[p - 1]) or not lines[p - 1].strip()):
            p -= 1
        # но тело предыдущей записи не должно быть съедено: тело = не комментарий/пустая на отступе 12
        entries.append([re.match(r"^ {12}([a-z_0-9]+)", lines[s]).group(1), p, None])
    for k, e in enumerate(entries):
        nxt = entries[k + 1][1] if k + 1 < len(entries) else end
        e[2] = nxt - 1
    return start, end, [tuple(e) for e in entries]


STRING = re.compile(r'("(?:[^"\\\n]|\\.)*")')


def rewrite_text(text, mapping, var, group):
    """Переписывает всё, кроме строковых литералов (ключи конфига вроде "game.anispeed" не трогаем)."""
    parts = STRING.split(text)
    for i in range(0, len(parts), 2):
        parts[i] = rewrite_code(parts[i], mapping, var, group)
    return "".join(parts)


def rewrite_code(text, mapping, var, group):
    fields = sorted(mapping, key=len, reverse=True)
    alt = "|".join(fields)
    recv = "|".join(RECEIVERS)
    pat = re.compile(r"(?<![\w.])(%s)([ \t]*\n[ \t]*)?\.(%s)\b(?!\s*\()" % (recv, alt))
    text = pat.sub(lambda m: "%s%s.%s.%s" % (m.group(1), m.group(2) or "", var, mapping[m.group(3)]), text)
    # цепочки `.scene.old` (например `self.scene.old`)
    pat2 = re.compile(r"(\.scene)\.(%s)\b(?!\s*\()" % alt)
    text = pat2.sub(lambda m: "%s.%s.%s" % (m.group(1), var, mapping[m.group(2)]), text)
    pat3 = re.compile(r"\[`(?:Self|GameScene)::(%s)`\]" % alt)
    text = pat3.sub(lambda m: "[`%s::%s`]" % (group, mapping[m.group(1)]), text)
    return text


def snake_file(name):
    return name


def do_delete(names):
    lines = MOD.read_text().split("\n")
    start, end, blocks = parse_struct(lines)
    drop = set()
    for n in names:
        b = next(b for b in blocks if b[0] == n)
        drop.update(range(b[1], b[2] + 1))
    lines = [l for i, l in enumerate(lines) if i not in drop]
    MOD.write_text("\n".join(lines))
    c = CTOR.read_text().split("\n")
    cs, ce, ents = parse_ctor(c)
    drop = set()
    for n in names:
        e = next(e for e in ents if e[0] == n)
        drop.update(range(e[1], e[2] + 1))
    c = [l for i, l in enumerate(c) if i not in drop]
    CTOR.write_text("\n".join(c))


def do_move(args):
    pairs = [p.split("=") for p in args.fields.split(",") if p]
    mapping = {a: b for a, b in pairs}
    order_new = [b for _, b in pairs]
    lines = MOD.read_text().split("\n")
    start, end, blocks = parse_struct(lines)
    names = [b[0] for b in blocks]
    for a in mapping:
        if a not in names:
            sys.exit("нет поля %s в GameScene" % a)
    rest = [n for n in names if n not in mapping]
    if args.var in rest:
        sys.exit("имя %s занято полем GameScene" % args.var)
    # --- struct
    sel = [b for b in blocks if b[0] in mapping]
    out_fields = []
    for name, f, l in sel:
        out_fields.extend(lines[f:l])
        fl = lines[l].strip()
        fl = re.sub(r"^%s:" % re.escape(name), "pub(in crate::level::scene) %s:" % mapping[name], fl)
        out_fields.append("    " + fl.replace("super::", "crate::level::"))
    fixed = out_fields
    body = "\n".join(fixed)
    news = set(mapping.values())
    body = re.sub(r"\[`Self::(\w+)`\]", lambda m: m.group(0) if m.group(1) in news else "[`GameScene::%s`]" % m.group(1), body)
    body = body.replace("super::", "crate::level::")
    STATE.mkdir(exist_ok=True)
    sf = STATE / (args.file + ".rs")
    sf.write_text(
        "use crate::level::scene::*;\n\n/// %s\npub(in crate::level::scene) struct %s {\n%s\n}\n"
        % (args.doc, args.group, body)
    )
    # mod.rs: state
    first = sel[0][1]
    drop = set()
    for name, f, l in sel:
        drop.update(range(f, l + 1))
    new_lines = []
    for i, ln in enumerate(lines):
        if i == first:
            new_lines.append("    /// %s" % args.doc)
            new_lines.append("    %s: %s," % (args.var, args.group))
        if i in drop:
            continue
        new_lines.append(ln)
    lines = new_lines
    if "mod state;" not in "\n".join(lines):
        idx = next(i for i, l in enumerate(lines) if l == "mod snapshot;")
        lines.insert(idx + 1, "mod state;")
        idx = next(i for i, l in enumerate(lines) if l.startswith("use self::settings::*;"))
        lines.insert(idx + 1, "use self::state::*;")
    MOD.write_text("\n".join(lines))
    # state/mod.rs
    sm = STATE / "mod.rs"
    existing = sm.read_text() if sm.exists() else ""
    line = "mod %s;\npub(in crate::level::scene) use self::%s::%s;\n" % (args.file, args.file, args.group)
    if line not in existing:
        sm.write_text(existing + line)
    # --- конструктор
    c = CTOR.read_text().split("\n")
    cs, ce, ents = parse_ctor(c)
    en = {e[0]: e for e in ents}
    for a in mapping:
        if a not in en:
            sys.exit("нет записи %s в конструкторе" % a)
    # записи группы в исходном порядке литерала
    group_ents = [e for e in ents if e[0] in mapping]
    block = ["            %s: %s {" % (args.var, args.group)]
    for name, f, l in group_ents:
        chunk = c[f : l + 1]
        for ln in chunk:
            block.append(("    " + ln) if ln.strip() else ln)
        # переименование и shorthand
        for k in range(len(block) - (l - f + 1), len(block)):
            ln = block[k]
            m = re.match(r"^ {16}%s:" % re.escape(name), ln)
            if m:
                block[k] = re.sub(r"^( {16})%s:" % re.escape(name), r"\1%s:" % mapping[name], ln, count=1)
                break
            m = re.match(r"^ {16}%s ?,\s*$" % re.escape(name), ln)
            if m:
                block[k] = "                %s,"  % name if mapping[name] == name else "                %s: %s," % (mapping[name], name)
                break
    block.append("            },")
    drop = set()
    for name, f, l in group_ents:
        drop.update(range(f, l + 1))
    new_c = []
    placed = False
    for i, ln in enumerate(c):
        if i == group_ents[0][1] and not placed:
            new_c.extend(block)
            placed = True
        if i in drop:
            continue
        new_c.append(ln)
    CTOR.write_text("\n".join(new_c))
    # --- обращения
    rewrite_all({a: b for a, b in mapping.items()}, args.var, args.group, skip={sf})
    VAR[0] = args.var
    leftovers(mapping)



def split_items(body):
    items, depth, cur = [], 0, ""
    for ch in body:
        if ch in "([{":
            depth += 1
        elif ch in ")]}":
            depth -= 1
        if ch == "," and depth == 0:
            items.append(cur)
            cur = ""
        else:
            cur += ch
    if cur.strip():
        items.append(cur)
    return [i.strip() for i in items if i.strip()]


def fix_destructures(text, mapping, var, group):
    """`let Self { old, f: pat, .. } = ..` -> `let Self { var: Group { new: old, new2: pat, .. }, .. } = ..`"""
    out, pos = [], 0
    for m in re.finditer(r"let Self \{", text):
        if m.start() < pos:
            continue
        i = m.end()
        depth = 1
        while depth:
            c = text[i]
            depth += (c == "{") - (c == "}")
            i += 1
        body = text[m.end() : i - 1]
        items = split_items(body)
        moved, kept, existing = [], [], None
        for it in items:
            name = re.match(r"^([a-z_0-9]+)", it)
            name = name.group(1) if name else ""
            if name in mapping and not it.startswith(name + ": " + group):
                rest = it[len(name):].strip()
                if rest.startswith(":"):
                    moved.append("%s: %s" % (mapping[name], rest[1:].strip()))
                else:
                    moved.append(name if mapping[name] == name else "%s: %s" % (mapping[name], name))
            elif name == var and it.startswith(var + ":"):
                existing = it
            else:
                kept.append(it)
        if not moved:
            continue
        if existing:
            mm = re.match(r"^%s:\s*%s\s*\{(.*)\}$" % (var, group), existing, re.S)
            inner = split_items(mm.group(1))
            inner = [x for x in inner if x != ".."] + moved + [".."]
        else:
            inner = moved + [".."]
        has_rest = ".." in kept
        kept = [k for k in kept if k != ".."]
        kept.append("%s: %s { %s }" % (var, group, ", ".join(inner)))
        if has_rest:
            kept.append("..")
        out.append(text[pos : m.end()])
        out.append(" " + ", ".join(kept) + " ")
        pos = i - 1
    out.append(text[pos:])
    return "".join(out)


def rewrite_all(mapping, var, group, skip=()):
    for p in sorted(SCENE.rglob("*.rs")):
        if p in skip:
            continue
        t = p.read_text()
        # не трогаем литерал-конструктор: он уже переписан, а `self.x` там нет
        n = rewrite_text(t, mapping, var, group)
        n = fix_destructures(n, mapping, var, group)
        if n != t:
            p.write_text(n)


VAR = [None]


def leftovers(mapping):
    alt = "|".join(k for k in mapping if k != VAR[0])
    if not alt:
        return
    pat = re.compile(r"(?<!\.%s)\.\s*(%s)\b(?!\s*\()" % (VAR[0], alt))
    for p in sorted(SCENE.rglob("*.rs")):
        for i, ln in enumerate(p.read_text().split("\n"), 1):
            if p.name == "constructors.rs" and False:
                continue
            if pat.search(ln) and not ln.lstrip().startswith("//"):
                print("остаток %s:%d: %s" % (p.relative_to(ROOT), i, ln.strip()[:140]))


def do_fix(args):
    pairs = [p.split("=") for p in args.fields.split(",") if p]
    mapping = {a: b for a, b in pairs}
    rev = {b: a for a, b in pairs}
    edits = {}  # path -> list of (start, end, repl)
    seen = set()
    for raw in Path(args.fix_from).read_text().splitlines():
        try:
            d = json.loads(raw)
        except ValueError:
            continue
        if d.get("reason") != "compiler-message":
            continue
        m = d["message"]
        code = (m.get("code") or {}).get("code")
        if code not in ("E0609", "E0610", "E0615"):
            continue
        for sp in m["spans"]:
            if not sp["is_primary"]:
                continue
            path = ROOT / sp["file_name"] if not Path(sp["file_name"]).is_absolute() else Path(sp["file_name"])
            key = (str(path), sp["byte_start"])
            if key in seen:
                continue
            seen.add(key)
            msg = m["message"]
            mm = re.match(r"(?:no field|attempted to take value of method) `(\w+)` on type `(.*)`", msg)
            if code in ("E0609", "E0615") and mm and mm.group(1) in mapping and "GameScene" in mm.group(2):
                edits.setdefault(path, []).append((sp["byte_start"], sp["byte_end"], "%s.%s" % (args.var, mapping[mm.group(1)])))
            elif code == "E0609" and mm and mm.group(1) == args.var and "GameScene" not in mm.group(2):
                edits.setdefault(path, []).append((sp["byte_start"], sp["byte_end"], "REVERT"))
            elif code == "E0610" or (code == "E0609" and mm and mm.group(1) in rev):
                edits.setdefault(path, []).append((sp["byte_start"], sp["byte_end"], "REVERT2"))
    for path, es in edits.items():
        b = path.read_bytes()
        for s, e, r in sorted(es, reverse=True):
            if r == "REVERT":
                # `var` .new -> old
                tail = re.match(rb"\.(\w+)", b[e:])
                if not tail or tail.group(1).decode() not in rev:
                    print("откат не распознан %s@%d" % (path, s))
                    continue
                old = rev[tail.group(1).decode()]
                b = b[:s] + old.encode() + b[e + tail.end():]
            elif r == "REVERT2":
                name = b[s:e].decode()
                pre = b[max(0, s - 40):s].decode()
                mm = re.search(r"\b%s\.$" % re.escape(args.var), pre)
                if name in rev and mm:
                    b = b[: s - len(args.var) - 1] + rev[name].encode() + b[e:]
                else:
                    print("откат2 не распознан %s@%d %s" % (path, s, name))
            else:
                b = b[:s] + r.encode() + b[e:]
        path.write_bytes(b)
        print("правлено %s: %d" % (path.relative_to(ROOT), len(es)))


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--group")
    ap.add_argument("--var")
    ap.add_argument("--file")
    ap.add_argument("--doc", default="")
    ap.add_argument("--fields")
    ap.add_argument("--delete")
    ap.add_argument("--fix-from")
    a = ap.parse_args()
    if a.delete:
        do_delete(a.delete.split(","))
    elif a.fix_from:
        do_fix(a)
    else:
        do_move(a)


if __name__ == "__main__":
    main()
