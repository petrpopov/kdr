#!/usr/bin/env bash
# Drive the ORIGINAL mll_fs.dll hdd_sub_fs (via harness.exe under wine) over a deterministic disk
# tree staged with FIXED modification times, and emit one golden line per path:
#   {"path":..,"exists":..,"size":..,"is_dir":..,"date":..}
# Commit to tests/golden/hdd/meta.jsonl. Run build.sh first. The replay test rebuilds an identical
# tree hermetically (no game data needed).
#
# hdd `date` == the file's raw unix mtime (UTC, no timezone conversion — unlike zip's DOS-local
# time), confirmed exact against the mtimes set below. For a NON-existent path the original's
# file_size/date are uninitialized garbage, so the harness only records the well-defined
# exists==false for those (see oracle/KNOWN_DIVERGENCES.md).
set -euo pipefail
RUNDIR="${1:-/tmp/dcall}"
WINE="${WINE:-/Applications/Wine Stable.app/Contents/Resources/wine/bin/wine}"
export WINEDEBUG=-all

# Deterministic tree with fixed mtimes (must match tests/direct_call_replay.rs::hdd_* fixture).
python3 - "$RUNDIR/hdd_root" <<'PY'
import os, shutil, sys
root = sys.argv[1]
shutil.rmtree(root, ignore_errors=True)
os.makedirs(root + '/sub')
open(root + '/file.txt', 'wb').write(b'hello hdd\n')      # 10 bytes
open(root + '/sub/inner.txt', 'wb').write(b'inner\n')     # 6 bytes
os.utime(root + '/file.txt',      (1000000000, 1000000000))
os.utime(root + '/sub/inner.txt', (1200000000, 1200000000))
os.utime(root + '/sub',           (1100000000, 1100000000))
PY

PATHS=(
  "file.txt"
  "FILE.TXT"         # case-insensitive
  "sub"              # directory
  "sub/"             # trailing slash normalizes away
  "sub/inner.txt"    # nested file
  "Sub/Inner.TXT"    # nested, mixed case
  "sub/deep"         # non-existent under a real dir
  "missing.txt"      # non-existent
  ""                 # empty/root path
)

cd "$RUNDIR"
for p in "${PATHS[@]}"; do
  "$WINE" harness.exe hdd "hdd_root" "$p" 2>/dev/null
done | tr -d '\r' # wine emits CRLF in text mode; commit LF goldens
