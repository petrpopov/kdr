#!/usr/bin/env bash
# Build the NON-VERIFYING vis_mesh load-spike (mingw i686) and stage a wine run dir with the ORIGINAL
# vis_mesh.dll + its 5 dependency DLLs. Then: wine "$OUT/load_spike.exe" "$OUT"  (prints LOAD OK).
# This diffs nothing — it only de-risks the deferred oracle's LoadLibrary/GetProcAddress transport.
# See README.md + ../../DEFERRED-ORACLE.md. Gates nothing (optional).
set -euo pipefail
cd "$(dirname "$0")"
# Папка игры: KDR_GAME_DIR из окружения или из ../.cargo/config.toml (tools/kdr_env.py); нет — ошибка.
GAME="$(python3 ../../../../../tools/kdr_env.py KDR_GAME_DIR)" || exit 1
OUT="${1:-/tmp/vis_mesh_dcall}"

i686-w64-mingw32-gcc -O2 -o load_spike.exe load_spike.c
# The VERIFYING agent of the differential oracle (see trace_oracle.c + ../../DEFERRED-ORACLE.md).
i686-w64-mingw32-gcc -O2 -o trace_oracle.exe trace_oracle.c
rm -rf "$OUT"; mkdir -p "$OUT"
cp load_spike.exe trace_oracle.exe "$OUT/"
# vis_mesh's import table: stlport, mutual, mll_fs, Storage, vis (+ MSVCR110 CRT redist if present);
# mll_fs pulls in boost_regex + zlib transitively, so stage those too.
for d in stlport mutual mll_fs Storage vis vis_mesh boost_regex zlib MSVCR110; do
  cp "$GAME/$d.dll" "$OUT/" 2>/dev/null || echo "WARN: $d.dll not found in $GAME (may be a wine builtin)"
done
echo "OK -> $OUT (load_spike.exe + original DLLs). Run: wine \"$OUT/load_spike.exe\" \"$OUT\""
