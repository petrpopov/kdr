#!/usr/bin/env bash
# Drive the ORIGINAL mll_fs.dll mask_regex (via harness.exe under wine) over a fixed corpus of
# (mask, name) pairs and emit one golden line per case: {"mask":..,"name":..,"match":true|false}.
# `mask_regex::is_valid(name)` == "does <name> match DOS-mask <mask>". Deterministic; commit the
# result to crates/mll_fs/tests/golden/mask/match.jsonl. Run build.sh first.
#
# The corpus is WELL-DEFINED masks only. Degenerate masks that make the original's boost regex
# throw — empty mask, and any mask containing an unescaped '(' or ')' (the ctor does not escape
# parens) — are intentionally excluded and documented in KNOWN_DIVERGENCES.md, never fabricated.
set -euo pipefail
RUNDIR="${1:-/tmp/dcall}"
WINE="${WINE:-/Applications/Wine Stable.app/Contents/Resources/wine/bin/wine}"
export WINEDEBUG=-all

# Pairs are "<mask><US><name>" (US = 0x1f, never present in a mask/name) so masks/names may
# freely contain spaces, '|', etc.
US=$'\x1f'
PAIRS=(
  # --- '*' : literal stem + extension (the common engine masks) ---
  "*.txt${US}a.txt"
  "*.txt${US}readme.txt"
  "*.txt${US}a.dat"
  "*.txt${US}.txt"
  "*.txt${US}txt"
  "*.txt${US}dir/a.txt"
  "*.act${US}ann.act"
  "*.act${US}ann.seng"
  "*.seng${US}dialog.seng"
  "weapon_*.txt${US}weapon_ak47.txt"
  "weapon_*.txt${US}weapon_.txt"
  "weapon_*.txt${US}armor.txt"
  # --- '*' anywhere / zero-or-more / multi-'*' ---
  "*${US}"
  "*${US}anything123"
  "*${US}a/b"
  "**${US}whatever"
  "a*b${US}ab"
  "a*b${US}axxxb"
  # --- '*' wildcard class boundary (in-class vs out-of-class chars) ---
  "a*b${US}a-b"
  "a*b${US}a.b"
  "a*b${US}a(b"
  "a*b${US}a b"
  "a*b${US}a+b"
  "a*b${US}a=b"
  "a*b${US}a/b"
  "a*b${US}a|b"
  # --- '?' : exactly one class char, excludes '/' ---
  "?.act${US}a.act"
  "?.act${US}ab.act"
  "?.act${US}.act"
  "a?b${US}axb"
  "a?b${US}ab"
  "a?b${US}a/b"
  # --- literals: '.' and metachars are escaped (matched verbatim) ---
  "a.b${US}a.b"
  "a.b${US}axb"
  "readme.txt${US}readme.txt"
  "readme.txt${US}readmeXtxt"
  "a+b${US}a+b"
  "a+b${US}ab"
  "a\$b${US}a\$b"
  "a^b${US}a^b"
  "a{b${US}a{b"
  "a}b${US}a}b"
  "a[b${US}a[b"
  "a]b${US}a]b"
  "a|b${US}a|b"
  "a-b${US}a-b"
  # --- case sensitivity (mask_regex itself is case-sensitive; fs_path lowercases separately) ---
  "*.TXT${US}a.txt"
  "ABC${US}abc"
  "abc${US}abc"
  "abc${US}abcd"
)

cd "$RUNDIR"
for p in "${PAIRS[@]}"; do
  mask="${p%%${US}*}"
  name="${p##*${US}}"
  "$WINE" harness.exe mask "$mask" "$name" 2>/dev/null
done | tr -d '\r' # wine emits CRLF in text mode; commit LF goldens
