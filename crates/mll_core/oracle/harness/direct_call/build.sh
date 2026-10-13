#!/usr/bin/env bash
# Build the direct-call harness (mingw i686) and stage a wine run dir with the ORIGINAL
# mll_core.dll + its runtime deps (stlport.dll). MSVCR110.dll is resolved from the wine prefix's
# system dir (wine ships it); we copy it in too when present so the run dir is self-contained.
# Then `capture_printf.sh` drives the harness to (re)generate the printf golden.
set -euo pipefail
cd "$(dirname "$0")"
# Папка игры: KDR_GAME_DIR из окружения или из ../.cargo/config.toml (tools/kdr_env.py); нет — ошибка.
GAME="$(python3 ../../../../../tools/kdr_env.py KDR_GAME_DIR)" || exit 1
OUT="${1:-/tmp/dcall_core}"

i686-w64-mingw32-gcc -O2 -o harness.exe harness.c
rm -rf "$OUT"; mkdir -p "$OUT"
cp harness.exe "$OUT/"
for d in mll_core stlport; do
  cp "$GAME/$d.dll" "$OUT/" 2>/dev/null || echo "WARN: $d.dll not found in $GAME"
done
# MSVCR110.dll: prefer the game dir, else the wine prefix's syswow64 (32-bit). Harmless if absent —
# LoadLibrary will still find it on wine's default search path.
for cand in \
  "$GAME/MSVCR110.dll" \
  "${WINEPREFIX:-$HOME/.wine}/drive_c/windows/syswow64/msvcr110.dll"; do
  [ -f "$cand" ] && cp "$cand" "$OUT/msvcr110.dll" && break
done
echo "OK -> $OUT (harness.exe + original DLLs). Run capture_printf.sh $OUT."
