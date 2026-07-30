#!/usr/bin/env python3
"""The durable recon annotation layer: what agents have already worked out.

Append-only JSONL, keyed by (binary sha256, function address), living in GIT --
not in the cache. The cache is derived and gets rebuilt; these notes are the
expensive part and must survive --rebuild, a wiped ~/.cache, and a branch switch.
They are also what a human reviews in a diff.

recon_normalize.py stamps them into the pseudocode header, which makes them the
function's `docstring` in the graph -- so "which functions do we already
understand about lighting" is an ordinary search, not a grep through prose.

Usage:
  python3 tools/recon_note.py add --target kdgame --ea 0x4ACDA0 \
      --title "gamma ramp" --body "ramp[i]=pow(i/255,1/gamma)*65535" \
      --tags gamma,video --status understood
  python3 tools/recon_note.py list --target kdgame --tag gamma
  python3 tools/recon_note.py list --target kdgame --status unresolved
"""
import argparse
import json
import os
import sys
import time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import recon_corpus

STATUSES = ("understood", "partial", "unresolved")

REPO_ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))


def annotations_path(stem):
    return os.path.join(REPO_ROOT, "recon", "annotations", f"{stem}.jsonl")


def normalize_ea(ea):
    return f"0x{int(ea, 16):X}"


def add(path, ea, sha256, title, body, tags, status, by, when=None):
    if status not in STATUSES:
        raise ValueError(f"status must be one of {STATUSES}, got {status!r}")
    rec = {
        "sha256": sha256,
        "ea": normalize_ea(ea),
        "title": title,
        "body": body,
        "tags": list(tags),
        "status": status,
        "by": by,
        "date": when or time.strftime("%Y-%m-%d"),
    }
    os.makedirs(os.path.dirname(os.path.abspath(path)), exist_ok=True)
    with open(path, "a", encoding="utf-8") as fh:
        fh.write(json.dumps(rec, ensure_ascii=False, sort_keys=True) + "\n")
    return rec


def load(path, sha256=None):
    """-> {ea: [record, ...]} in file order (oldest first). Records whose
    sha256 does not match are skipped when sha256 is given: a note written
    against a DIFFERENT build of the binary may point at a different function."""
    out = {}
    if not os.path.isfile(path):
        return out
    with open(path, encoding="utf-8") as fh:
        for line in fh:
            line = line.strip()
            if not line:
                continue
            rec = json.loads(line)
            if sha256 and rec.get("sha256") != sha256:
                continue
            out.setdefault(rec["ea"], []).append(rec)
    return out


def cmd_add(args):
    corpus = recon_corpus.Corpus(recon_corpus.cache_dir_for(args.target))
    ea = normalize_ea(args.ea)
    if ea not in corpus.functions:
        print(f"warning: {ea} is not a known function in the {args.target} corpus")
    rec = add(
        annotations_path(args.target), ea=ea, sha256=corpus.sha256,
        title=args.title, body=args.body,
        tags=[t for t in args.tags.split(",") if t],
        status=args.status, by=args.by,
    )
    print(f"{annotations_path(args.target)}: + {rec['ea']} [{rec['status']}] {rec['title']}")


def cmd_list(args):
    corpus = recon_corpus.Corpus(recon_corpus.cache_dir_for(args.target))
    notes = load(annotations_path(args.target), sha256=corpus.sha256)
    n = 0
    for ea in sorted(notes, key=lambda x: int(x, 16)):
        for rec in notes[ea]:
            if args.tag and args.tag not in rec["tags"]:
                continue
            if args.status and rec["status"] != args.status:
                continue
            fn = corpus.functions.get(ea)
            name = fn.name if fn else "?"
            print(f"{ea}  {name:24} [{rec['status']:10}] {rec['title']}")
            if rec["body"]:
                print(f"    {rec['body']}")
            n += 1
    print(f"-- {n} note(s) --", file=sys.stderr)


def main():
    ap = argparse.ArgumentParser(description=__doc__,
                                 formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = ap.add_subparsers(dest="cmd", required=True)

    p = sub.add_parser("add")
    p.add_argument("--target", default="kdgame")
    p.add_argument("--ea", required=True)
    p.add_argument("--title", required=True)
    p.add_argument("--body", default="")
    p.add_argument("--tags", default="")
    p.add_argument("--status", default="partial", choices=STATUSES)
    p.add_argument("--by", default="claude")
    p.set_defaults(fn=cmd_add)

    p = sub.add_parser("list")
    p.add_argument("--target", default="kdgame")
    p.add_argument("--tag")
    p.add_argument("--status", choices=STATUSES)
    p.set_defaults(fn=cmd_list)

    args = ap.parse_args()
    args.fn(args)


if __name__ == "__main__":
    main()
