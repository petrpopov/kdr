#!/usr/bin/env bash
# Drive the ORIGINAL mll_fs.dll (via harness.exe under wine) over a fixed set of raw paths and
# emit one golden line per case: {"input": "...", "norm": "..."}. Deterministic; commit the
# result to crates/mll_fs/tests/golden/fs_path/norm.jsonl. Run build.sh first.
set -euo pipefail
RUNDIR="${1:-/tmp/dcall}"
WINE="${WINE:-/Applications/Wine Stable.app/Contents/Resources/wine/bin/wine}"
export WINEDEBUG=-all

# Fixed input corpus: covers case, separators, leading/trailing '/', '//', '.'/'..', nesting.
INPUTS=(
  'Scripts\Acts\ann.act'
  '/Pictures/Interface/'
  'MixEd\Slash/Style'
  'a//b/./c'
  'x/../y'
  'UPPER'
  'already/lower'
  '/leadingonly'
  'trailingonly/'
  'a\b\c\d'
  ''
  '/'
  'single'
  'DEEP/Nested\Path/With.Dots.txt'
)

cd "$RUNDIR"
for in in "${INPUTS[@]}"; do
  "$WINE" harness.exe fspath "$in" 2>/dev/null
done | tr -d '\r' # wine emits CRLF in text mode; commit LF goldens
