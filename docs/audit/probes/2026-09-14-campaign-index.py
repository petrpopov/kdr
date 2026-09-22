#!/usr/bin/env python3
"""Static ACT source dependency inventory. Does not execute/compile the game.

This is a source index, not an alternate game interpreter or a satisfiability oracle.
Retains declaration bodies, guards, call arguments, source lines, duplicate definitions,
and lexical references. A graph path means potential dependency, never playthrough proof.
"""
from pathlib import Path
import hashlib
import json
import os
import re
from collections import Counter, defaultdict

ROOT = Path(__file__).resolve().parents[3]
GAME = Path(os.environ.get("KDR_GAME_DIR", "/Volumes/T7/Games/ParadiseCrackedRemaster"))
TOKEN = re.compile(r'"(?:\\.|[^"\\])*"|[A-Za-z_][A-Za-z_0-9]*|(?:\d+\.\d+|\d+|\.\d+)|>=|<=|!=|==|[^\s]')
FIELDS = {"task", "start_task", "end_task", "holder", "remind", "depends_on", "on"}
IDENT = re.compile(r"^[A-Za-z_][A-Za-z_0-9]*$")


def mask_comments(s):
    # Quoted strings win over comment openers; preserve character positions and newlines.
    pattern = re.compile(r'"(?:\\.|[^"\\])*"|/\*.*?\*/|//[^\n]*', re.S)
    return pattern.sub(lambda m: m[0] if m[0].startswith('"') else re.sub(r"[^\n]", " ", m[0]), s)


def index_file(path):
    raw = path.read_bytes()
    source = mask_comments(raw.decode("cp1251"))
    ts = [(m[0], m.start(), m.end()) for m in TOKEN.finditer(source)]
    n = len(ts)
    line = lambda pos: source.count("\n", 0, pos) + 1
    text = lambda a, b: source[ts[a][1]:ts[b-1][2]].strip() if b > a else ""

    def terminated(i):
        depth = 0
        start = i
        while i < n:
            t = ts[i][0]
            if t == "(": depth += 1
            elif t == ")": depth -= 1
            if depth == 0 and t in (";", "."): break
            i += 1
        return i, {"text": text(start, i), "line": line(ts[start][1]) if start < n else line(len(source)),
                   "tokens": [t[0] for t in ts[start:i]]}

    decls, errors = [], []
    i = 0
    while i < n:
        if ts[i][0] in (";", "."):
            i += 1
            continue
        start = i
        kind = ts[i][0].lower()
        if kind in ("quest", "counter", "condition", "trigger", "strigger", "task"):
            i += 1
            prefix_disabled = i < n and ts[i][0].lower() == "disabled"
            if prefix_disabled: i += 1
            name = ts[i][0] if i < n else ""
            if not IDENT.match(name):
                errors.append({"line": line(ts[start][1]), "reason": "no declaration name", "token": name})
                i = terminated(i)[0] + 1
                continue
            i += 1
        elif i + 1 < n and IDENT.match(ts[i][0]) and ts[i+1][0] == "=":
            name = ts[i][0]
            kind = "act"
            prefix_disabled = False
            i += 1
        else:
            end = terminated(i)[0]
            errors.append({"line": line(ts[start][1]), "reason": "unrecognised top-level source", "text": text(start, end)})
            i = end + 1
            continue
        suffix_disabled = i < n and ts[i][0].lower() == "disabled"
        if suffix_disabled: i += 1
        record = {"id": f"{path.name}:{line(ts[start][1])}:{name}", "name": name,
                  "kind": kind, "path": str(path), "line": line(ts[start][1]),
                  "disabled": prefix_disabled or suffix_disabled, "parts": []}
        if i < n and ts[i][0] == "=": i += 1
        if kind == "quest":
            while i < n and ts[i][0].lower() in FIELDS:
                field = ts[i][0].lower()
                i += 1
                if field == "on":
                    field += " " + ts[i][0].lower()
                    i += 1
                if i >= n or ts[i][0] != ":":
                    errors.append({"line": line(ts[min(i,n-1)][1]), "reason": "missing field colon", "name": name})
                    break
                i += 1
                end, part = terminated(i)
                part["role"] = field
                record["parts"].append(part)
                i = end + 1
        else:
            end, part = terminated(i)
            part["role"] = "body"
            record["parts"].append(part)
            i = end + 1
        record["end_line"] = line(ts[min(i-1,n-1)][2])
        decls.append(record)
    return {"path": str(path), "sha256": hashlib.sha256(raw).hexdigest(),
            "declarations": decls, "unindexed_fragments": errors}


def calls(tokens):
    for i in range(len(tokens)-1):
        if not IDENT.match(tokens[i]) or tokens[i+1] != "(": continue
        depth, j, arg, args = 1, i+2, [], []
        while j < len(tokens) and depth:
            t = tokens[j]
            if t == "(": depth += 1
            elif t == ")": depth -= 1
            if depth == 0:
                if arg: args.append("".join(arg))
                break
            if depth == 1 and t == ",":
                args.append("".join(arg)); arg = []
            else: arg.append(t)
            j += 1
        yield {"verb": tokens[i].lower(), "args": args, "balanced": depth == 0}


def top_split(tokens, operator):
    depth = 0
    for i, t in enumerate(tokens):
        if t == "(": depth += 1
        elif t == ")": depth -= 1
        elif depth == 0 and t == operator: return i
    return None


def action_shape(tokens):
    # ACT operator precedence: & binds tighter than |, both right-associative.
    for op, kind in [("|", "parallel"), ("&", "sequence")]:
        i = top_split(tokens, op)
        if i is not None:
            return {"kind": kind, "children": [action_shape(tokens[:i]), action_shape(tokens[i+1:])]}
    if len(tokens) >= 2 and tokens[0] == "(" and tokens[-1] == ")":
        return action_shape(tokens[1:-1])
    if len(tokens) >= 3 and tokens[1] == "(" and tokens[-1] == ")":
        if tokens[0].lower() in {"sscene", "scene", "report"}:
            return {"kind": tokens[0].lower(), "children": [action_shape(tokens[2:-1])]}
        return {"kind": "call", "verb": tokens[0].lower(), "text": "".join(tokens)}
    if len(tokens) == 1 and IDENT.match(tokens[0]):
        return {"kind": "name", "name": tokens[0]}
    return {"kind": "unclassified", "text": "".join(tokens)}


def contains_say(node):
    return node.get("verb") == "say" or any(contains_say(c) for c in node.get("children", []))


def modal_parallel_sites(node, path="root"):
    if node["kind"] == "parallel" and any(contains_say(c) for c in node["children"]):
        yield path
    for i, child in enumerate(node.get("children", [])):
        yield from modal_parallel_sites(child, f"{path}.{i}")


def main():
    files = [index_file(p) for p in sorted((GAME / "Data_unpacked/kdr_scripts/Scripts/acts").glob("*.act"), key=lambda p:p.name.lower())]
    decls = [d for f in files for d in f["declarations"]]
    by_name = defaultdict(list)
    for d in decls: by_name[d["name"].lower()].append(d)
    edges, sites, modal_parallel = [], [], []
    for d in decls:
        for part in d["parts"]:
            toks = part.pop("tokens")
            part["calls"] = list(calls(toks))
            actions = None
            if d["kind"] == "act" or part["role"].startswith("on "):
                actions = toks
            elif d["kind"] in {"trigger", "strigger"}:
                colon = top_split(toks, ":")
                if colon is not None:
                    part["guard"] = "".join(toks[:colon])
                    actions = toks[colon+1:]
            if actions is not None:
                part["action_shape"] = action_shape(actions)
                for nested in modal_parallel_sites(part["action_shape"]):
                    modal_parallel.append({"owner":d["id"], "role":part["role"], "nested_path":nested,
                        "caveat":"syntactic parallel containing explicit say; not an execution trace"})
            for call in part["calls"]:
                sites.append({"owner":d["id"], "owner_kind":d["kind"], "role":part["role"],
                              "line":part["line"], "path":d["path"], **call})
            for name in sorted(set(t.lower() for t in toks if IDENT.match(t)) & by_name.keys()):
                edges.append({"source":d["id"], "role":part["role"], "name":name,
                              "targets":[x["id"] for x in by_name[name]], "kind":"lexical_reference",
                              "caveat":"all duplicate candidates retained; not a runtime-resolved edge"})
    important = {"alignment","movie","kill","die","shoot","qsend","eliminate","print","say","give"}
    # Explicit direct named-act expansion: retain every declaration when names repeat.
    adj = defaultdict(set)
    kinds = {d["id"]:d["kind"] for d in decls}
    for edge in edges:
        for target in edge["targets"]:
            if kinds[target] == "act": adj[edge["source"]].add(target)
    calls_by_owner = defaultdict(list)
    for site in sites: calls_by_owner[site["owner"]].append(site)
    impacts = []
    for root in decls:
        if root["kind"] not in {"quest","trigger","strigger"}: continue
        seen, todo = set(), [root["id"]]
        while todo:
            node = todo.pop()
            if node in seen: continue
            seen.add(node); todo.extend(adj[node] - seen)
        found = [s for node in sorted(seen) for s in calls_by_owner[node] if s["verb"] in important]
        if found: impacts.append({"root":root["id"], "possible_named_act_closure":sorted(seen), "sites":found})
    result = {"schema":1,"kind":"static-source-index-not-game-execution",
              "scope":"all ACT files under the audited primary scripts overlay",
              "limitations":["lexical dependency is not satisfiable reachability",
                 "no original ANTLR recovery emulated", "duplicate resolution deliberately not guessed",
                 "body text retains guard/operator order; this index does not evaluate it"],
              "files":files,"edges":edges,"interesting_calls":[s for s in sites if s["verb"] in important],
              "modal_parallel_sites": modal_parallel,
              "potential_impacts":impacts,
              "duplicates":{k:[d["id"] for d in v] for k,v in by_name.items() if len(v)>1},
              "counts":{"files":len(files),"nonempty_files":sum(bool(f["declarations"]) for f in files),
                "declarations":len(decls),"declaration_kinds":dict(Counter(d["kind"] for d in decls)),
                "unindexed_fragments":sum(len(f["unindexed_fragments"]) for f in files),
                "edges":len(edges),"calls_by_verb":dict(sorted(Counter(s["verb"] for s in sites).items()))}}
    print(json.dumps(result,ensure_ascii=False,indent=2))


if __name__ == "__main__": main()
