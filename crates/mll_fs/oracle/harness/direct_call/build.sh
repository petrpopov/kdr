#!/usr/bin/env bash
# Build the direct-call harness (mingw i686) and stage a wine run dir with the ORIGINAL
# mll_fs.dll + its runtime deps. Then `capture.sh` drives it to (re)generate goldens.
set -euo pipefail
cd "$(dirname "$0")"
# Папка игры: KDR_GAME_DIR из окружения или из ../.cargo/config.toml (tools/kdr_env.py); нет — ошибка.
GAME="$(python3 ../../../../../tools/kdr_env.py KDR_GAME_DIR)" || exit 1
OUT="${1:-/tmp/dcall}"

i686-w64-mingw32-gcc -O2 -o harness.exe harness.c
rm -rf "$OUT"; mkdir -p "$OUT"
cp harness.exe "$OUT/"
for d in mll_fs stlport boost_regex zlib; do
  cp "$GAME/$d.dll" "$OUT/" 2>/dev/null || echo "WARN: $d.dll not found in $GAME"
done
echo "OK -> $OUT (harness.exe + original DLLs). Run capture.sh $OUT."
