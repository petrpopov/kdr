#!/usr/bin/env bash
# Cross-compile the reconstructed Options.exe (Windows, 32-bit) from macOS/Linux.
# Requires mingw-w64 (brew install mingw-w64).
set -euo pipefail

SRC="$(cd "$(dirname "$0")" && pwd)"
OUT="${1:-$SRC/../build}"
mkdir -p "$OUT"

# 32-bit to match the original and to get DirectDraw7/Direct3D7 headers (d3d.h).
TRIPLE="${TRIPLE:-i686-w64-mingw32}"
WINDRES="$TRIPLE-windres"
GXX="$TRIPLE-g++"

echo "[1/2] resources"
"$WINDRES" --codepage=65001 -I "$SRC" "$SRC/Options.rc" "$OUT/Options_rc.o"

echo "[2/2] compile + link (static, self-contained)"
"$GXX" -std=c++17 -O2 -mwindows -finput-charset=UTF-8 -I "$SRC" \
    "$SRC/main.cpp" "$SRC/config.cpp" "$SRC/video_enum.cpp" "$SRC/modscan.cpp" \
    "$OUT/Options_rc.o" \
    -o "$OUT/Options.exe" \
    -static -static-libgcc -static-libstdc++ \
    -lcomctl32 -lshell32 -lgdi32 -luser32 -lole32

echo "OK -> $OUT/Options.exe"
